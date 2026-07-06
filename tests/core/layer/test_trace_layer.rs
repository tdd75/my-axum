use axum::body::to_bytes;
use axum::extract::State;
use axum::http::{Method, Request, StatusCode};
use axum::{Json, Router, routing::get};
use my_axum::{
    config::{setting::Setting, telemetry::LogFormat},
    core::db::{connection::get_db, instrumented::InstrumentedDb, query_counter},
    core::layer::trace_layer::{
        get_trace_layer, request_metrics_middleware, sql_query_count_middleware,
    },
    model::user::User,
};
use serde_json::json;
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use tracing::instrument::WithSubscriber;
use tracing_subscriber::{
    fmt::{MakeWriter, format::JsonFields},
    layer::SubscriberExt,
};

#[derive(Clone, Default)]
struct BufferWriter(Arc<Mutex<Vec<u8>>>);
struct BufferGuard(Arc<Mutex<Vec<u8>>>);

impl Write for BufferGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for BufferWriter {
    type Writer = BufferGuard;
    fn make_writer(&'a self) -> Self::Writer {
        BufferGuard(self.0.clone())
    }
}

#[tokio::test]
async fn test_trace_and_metrics_layers() {
    async fn post_handler(Json(payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
        Json(payload)
    }
    async fn ok_handler() -> &'static str {
        tracing::Span::current()
            .record("user_id", "u_42")
            .record("user_email", "alice@example.com");
        query_counter::increment();
        "ok"
    }

    let buffer = BufferWriter::default();
    let console = BufferWriter::default();
    let colored = BufferWriter::default();
    let subscriber = tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .fmt_fields(JsonFields::new())
                .event_format(LogFormat::Console)
                .with_ansi(false)
                .with_writer(console.clone()),
        )
        .with(
            tracing_subscriber::fmt::layer()
                .fmt_fields(JsonFields::new())
                .event_format(LogFormat::Console)
                .with_ansi(true)
                .with_writer(colored.clone()),
        )
        .with(
            tracing_subscriber::fmt::layer()
                .fmt_fields(JsonFields::new())
                .event_format(LogFormat::Json)
                .with_writer(buffer.clone()),
        );

    let app = Router::new()
        .route("/items/{id}", get(ok_handler).post(post_handler))
        .route("/failure", get(async || StatusCode::INTERNAL_SERVER_ERROR))
        .route(
            "/unavailable",
            get(async || StatusCode::SERVICE_UNAVAILABLE),
        )
        .layer(axum::middleware::from_fn(request_metrics_middleware))
        .layer(get_trace_layer())
        .layer(axum::middleware::from_fn(sql_query_count_middleware));

    // GET exercises JSON numeric response log and SQL query counter scoping
    let subscriber = tracing::Dispatch::new(subscriber);
    let ok = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/items/7?token=secret")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .with_subscriber(subscriber.clone())
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(query_counter::current(), 0);

    let output = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    let entry: serde_json::Value = output
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|v| v["message"] == "response")
        .expect("response log entry");
    assert_eq!(entry["level"], "INFO");
    assert_eq!(entry["source"], "api");
    assert_eq!(entry["service"], "my_axum");
    assert!(
        entry["timestamp"]
            .as_str()
            .unwrap()
            .parse::<jiff::Timestamp>()
            .is_ok()
    );
    assert!(entry["latency_ms"].is_number());
    assert!(entry["sql_time_ms"].is_number());
    assert_eq!(entry["sql_query_count"], 1);

    assert_eq!(entry["path"], "/items/7");
    assert_eq!(entry["route"], "/items/{id}");
    assert_eq!(entry["user_id"], "u_42");
    assert_eq!(entry["user_email"], "alice@example.com");
    let highlighted = String::from_utf8(colored.0.lock().unwrap().clone()).unwrap();
    assert!(highlighted.contains("\x1b[32mINFO"));
    assert!(!output.contains('\x1b'));
    assert_eq!(entry["status"], 200);
    assert!(entry["err"].is_null());
    let req = uuid::Uuid::parse_str(entry["request_id"].as_str().unwrap()).unwrap();
    let text = String::from_utf8(console.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("INFO [api] GET /items/7 200 ms="), "{text}");
    for line in [&text, &highlighted] {
        assert!(!line.contains("req=") && !line.contains("user="));
        assert!(!line.contains("alice@example.com") && !line.contains(&req.to_string()));
    }
    assert!(!text.contains("secret") && !output.contains("secret"));

    let failed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/failure")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .with_subscriber(subscriber.clone())
        .await
        .unwrap();
    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let unavailable = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/unavailable")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .with_subscriber(subscriber)
        .await
        .unwrap();
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);

    let output = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    let failure = output
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|v| v["status"] == 500)
        .unwrap();
    assert_eq!(failure["level"], "ERROR");
    assert_eq!(failure["err"], "http_500");
    assert!(failure["user_id"].is_null());
    assert!(failure["user_email"].is_null());

    let unavailable_log = output
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|v| v["status"] == 503)
        .unwrap();
    assert_eq!(unavailable_log["level"], "WARN");
    assert_eq!(unavailable_log["err"], "http_503");

    // POST JSON and 404 route both pass through cleanly
    let post = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/items/7")
                .header(axum::http::header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(json!({ "ok": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(post.status(), StatusCode::OK);

    let missing = app
        .oneshot(
            Request::builder()
                .uri("/missing")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_sql_query_count_middleware_direct_and_transaction() {
    async fn direct_handler(State(db): State<InstrumentedDb>) -> String {
        let mut db = db.clone();
        User::create()
            .email("query-count@example.com".to_string())
            .password("password123@".to_string())
            .role("user".to_string())
            .exec(&mut db)
            .await
            .unwrap();
        assert!(!query_counter::sql_time().is_zero());
        query_counter::current().to_string()
    }

    async fn txn_handler(State(db): State<InstrumentedDb>) -> String {
        let mut txn = db.begin_transaction().await.unwrap();
        User::create()
            .email("txn-query-count@example.com".to_string())
            .password("password123@".to_string())
            .role("user".to_string())
            .exec(&mut txn)
            .await
            .unwrap();
        assert!(!query_counter::sql_time().is_zero());
        let count = query_counter::current();
        txn.commit().await.unwrap();
        count.to_string()
    }

    let mut setting = Setting::new();
    setting.database_url = "sqlite::memory:".to_string();
    let raw_db = get_db(&setting).await.unwrap();
    raw_db.push_schema().await.unwrap();
    let db = InstrumentedDb::new(raw_db);

    let app = Router::new()
        .route("/direct", get(direct_handler))
        .route("/txn", get(txn_handler))
        .with_state(db)
        .layer(axum::middleware::from_fn(sql_query_count_middleware));

    for path in ["/direct", "/txn"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(path)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], b"1");
        assert!(query_counter::sql_time().is_zero());
        assert_eq!(query_counter::current(), 0);
    }
}

use axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS;
use axum::http::{Method, Request, StatusCode};
use axum::{Router, routing::get};
use my_axum::core::layer::cors_layer::get_cors_layer;
use tower::ServiceExt;

#[tokio::test]
async fn test_cors_layer_simple_and_preflight_requests() {
    let app = Router::new()
        .route("/test", get(|| async { "ok" }))
        .layer(get_cors_layer());

    let simple = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/test")
                .header("Origin", "http://localhost:3000")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(simple.status(), StatusCode::OK);

    let preflight = app
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/test")
                .header("Origin", "http://localhost:3000")
                .header("Access-Control-Request-Method", "POST")
                .header(
                    "Access-Control-Request-Headers",
                    "content-type,accept-language",
                )
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(matches!(
        preflight.status(),
        StatusCode::OK | StatusCode::NO_CONTENT
    ));
    let allow_headers = preflight
        .headers()
        .get(ACCESS_CONTROL_ALLOW_HEADERS)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    assert!(allow_headers.contains("accept-language"));
}

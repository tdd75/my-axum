use crate::core::db::query_counter;
use axum::body::Body;
use axum::extract::MatchedPath;
use axum::http::{Request, Response};
use axum::{extract::Request as AxumRequest, middleware::Next, response::Response as AxumResponse};
use opentelemetry::{KeyValue, metrics::Histogram};
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tower_http::trace;
use tracing::{Level, Span, field::Empty};

// A no-op until telemetry installs a meter provider.
static REQUEST_DURATION: LazyLock<Histogram<f64>> = LazyLock::new(|| {
    opentelemetry::global::meter("my_axum")
        .f64_histogram("http.server.request.duration")
        .with_unit("s")
        // The SDK defaults are sized for milliseconds.
        .with_boundaries(vec![
            0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
        ])
        .build()
});

pub async fn sql_query_count_middleware(req: AxumRequest, next: Next) -> AxumResponse {
    query_counter::scope(next.run(req)).await
}

pub async fn request_metrics_middleware(req: AxumRequest, next: Next) -> AxumResponse {
    let method = req.method().to_string();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_string(), |path| path.as_str().to_string());
    let started = Instant::now();
    let response = next.run(req).await;
    REQUEST_DURATION.record(
        started.elapsed().as_secs_f64(),
        &[
            KeyValue::new("http.request.method", method),
            KeyValue::new("http.route", route),
            KeyValue::new(
                "http.response.status_code",
                i64::from(response.status().as_u16()),
            ),
        ],
    );
    response
}

fn duration_ms(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 100_000.0).round() / 100.0
}

#[allow(clippy::type_complexity)]
pub fn get_trace_layer() -> trace::TraceLayer<
    tower_http::classify::SharedClassifier<tower_http::classify::ServerErrorsAsFailures>,
    impl Fn(&Request<Body>) -> Span + Clone,
    trace::DefaultOnRequest,
    impl Fn(&Response<Body>, Duration, &Span) + Clone,
    trace::DefaultOnBodyChunk,
    trace::DefaultOnEos,
    trace::DefaultOnFailure,
> {
    trace::TraceLayer::new_for_http()
        .make_span_with(|request: &Request<Body>| {
            // The matched route keeps span names and metric labels free of ids.
            let route = request
                .extensions()
                .get::<MatchedPath>()
                .map_or("unmatched", |path| path.as_str());
            tracing::span!(
                Level::INFO,
                "request",
                request_id = display(uuid::Uuid::new_v4()),
                method = display(request.method()),
                user_id = Empty,
                user_email = Empty,
                uri = display(request.uri().path()),
                version = debug(request.version()),
                otel.name = format!("{} {}", request.method(), route),
                otel.kind = "server",
                http.route = route,
                http.response.status_code = Empty,
            )
        })
        .on_response(
            |response: &Response<Body>, latency: Duration, span: &Span| {
                let status = response.status().as_u16();
                span.record("http.response.status_code", status);
                let latency_ms = duration_ms(latency);
                let sql_time_ms = duration_ms(query_counter::sql_time());
                let sql_query_count = query_counter::current();
                macro_rules! response_log {
                    ($level:expr) => {
                        tracing::event!(name: "api_response", $level,
                            status, latency_ms, sql_time_ms, sql_query_count, "response")
                    };
                }
                if status >= 500 && status != 503 {
                    response_log!(Level::ERROR);
                } else if status == 503 || latency >= Duration::from_millis(500) {
                    response_log!(Level::WARN);
                } else {
                    response_log!(Level::INFO);
                }
            },
        )
}

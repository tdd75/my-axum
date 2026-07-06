use my_axum::config::telemetry::{get_subscriber, json_log_layer, with_sql_filter};
use opentelemetry::InstrumentationScope;
use opentelemetry::logs::{AnyValue, LoggerProvider, Severity};
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::logs::{LogProcessor, SdkLogRecord, SdkLoggerProvider};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::Level;
use tracing_subscriber::{
    EnvFilter,
    fmt::{self, format::JsonFields},
    layer::SubscriberExt,
};

#[derive(Debug)]
struct CapturedRecord {
    severity_number: Option<Severity>,
    severity_text: Option<String>,
    has_timestamp: bool,
    body: String,
}

#[derive(Clone, Debug, Default)]
struct CaptureProcessor(Arc<Mutex<Vec<CapturedRecord>>>);

impl LogProcessor for CaptureProcessor {
    fn emit(&self, data: &mut SdkLogRecord, _instrumentation: &InstrumentationScope) {
        let body = match data.body() {
            Some(AnyValue::String(s)) => s.as_str().to_string(),
            _ => String::new(),
        };
        self.0.lock().unwrap().push(CapturedRecord {
            severity_number: data.severity_number(),
            severity_text: data.severity_text().map(str::to_string),
            has_timestamp: data.timestamp().is_some(),
            body,
        });
    }

    fn force_flush(&self) -> OTelSdkResult {
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        Ok(())
    }
}

#[test]
fn test_telemetry_subscriber_and_sql_filter() {
    let (subscriber, _guards) = get_subscriber(None, false, None);
    assert!(std::mem::size_of_val(&subscriber) > 0);

    let silent =
        tracing_subscriber::registry().with(with_sql_filter(EnvFilter::new("debug"), false));
    tracing::subscriber::with_default(silent, || {
        assert!(!tracing::enabled!(target: "toasty::query", Level::DEBUG));
        assert!(!tracing::enabled!(target: "toasty_driver_postgresql", Level::DEBUG));
    });

    let verbose =
        tracing_subscriber::registry().with(with_sql_filter(EnvFilter::new("info"), true));
    tracing::subscriber::with_default(verbose, || {
        assert!(tracing::enabled!(target: "toasty::query", Level::DEBUG));
        assert!(tracing::enabled!(target: "toasty_driver_postgresql", Level::DEBUG));
    });
}

#[test]
fn test_json_log_layer_emits_unified_json_schema() {
    let captured = CaptureProcessor::default();
    let provider = SdkLoggerProvider::builder()
        .with_log_processor(captured.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(
            fmt::layer()
                .fmt_fields(JsonFields::new())
                .with_writer(std::io::sink),
        )
        .with(json_log_layer(provider.logger("my_axum")));

    tracing::subscriber::with_default(subscriber, || {
        let span = tracing::info_span!(
            "request",
            request_id = "11111111-1111-1111-1111-111111111111",
            user_id = "u_1",
            user_email = "alice@example.com",
            method = "GET",
            uri = "/items/1",
            http.route = "/items/{id}",
        );
        let _guard = span.enter();
        tracing::trace!("t");
        tracing::debug!("d");
        tracing::info!(
            name: "api_response",
            status = 200u16,
            latency_ms = 12.5f64,
            sql_time_ms = 3.2f64,
            sql_query_count = 2usize,
            "response"
        );
        tracing::warn!(task_id = 9, "slow");
        tracing::error!("boom");
    });

    let records = captured.0.lock().unwrap();
    assert_eq!(records.len(), 5);
    assert_eq!(records[0].severity_number, Some(Severity::Trace));
    assert_eq!(records[1].severity_number, Some(Severity::Debug));
    assert_eq!(records[2].severity_number, Some(Severity::Info));
    assert_eq!(records[2].severity_text.as_deref(), Some("INFO"));
    assert!(records[2].has_timestamp);
    let api: serde_json::Value = serde_json::from_str(&records[2].body).unwrap();
    assert_eq!(api["service"], "my_axum");
    assert_eq!(api["source"], "api");
    assert_eq!(api["message"], "response");
    assert_eq!(api["request_id"], "11111111-1111-1111-1111-111111111111");
    assert_eq!(api["user_email"], "alice@example.com");
    assert_eq!(api["status"], 200);
    assert_eq!(api["sql_query_count"], 2);

    assert_eq!(records[3].severity_number, Some(Severity::Warn));
    let warn: serde_json::Value = serde_json::from_str(&records[3].body).unwrap();
    assert_eq!(warn["fields"]["task_id"], 9);

    assert_eq!(records[4].severity_number, Some(Severity::Error));
}

#[test]
fn full_log_queue_drops_only_low_priority_events_and_drains_on_shutdown() {
    use my_axum::config::log_writer::LogWriter;
    use std::sync::mpsc;
    let (started, wait_started) = mpsc::channel();
    let (release, wait_release) = mpsc::channel();
    let wait_release = Mutex::new(wait_release);
    let (written, lines) = mpsc::channel();
    let (writer, guard) = LogWriter::new("test", 1, move |line| {
        let line = String::from_utf8_lossy(line);
        if line.contains("hold") {
            started.send(()).unwrap();
            wait_release
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
        }
        written
            .send((line.to_string(), std::thread::current().id()))
            .unwrap();
        Ok(())
    });
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(Level::TRACE)
        .with_writer(writer)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!("hold");
        wait_started.recv_timeout(Duration::from_secs(5)).unwrap();
        tracing::info!("queued");
        tracing::trace!("low");
        tracing::debug!("low");
        tracing::info!("low");
        tracing::warn!("warning");
        tracing::error!("failure");
        assert_eq!(guard.dropped(), 3);
        for message in ["warning", "failure"] {
            let (line, thread) = lines.try_recv().unwrap();
            assert!(line.contains(message));
            assert_eq!(thread, std::thread::current().id());
        }
        release.send(()).unwrap();
    });
    drop(guard);
    assert!(lines.try_recv().unwrap().0.contains("hold"));
    assert!(lines.try_recv().unwrap().0.contains("queued"));
    assert!(lines.try_recv().is_err());
}

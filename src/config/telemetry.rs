pub use super::console::LogFormat;
use super::log_writer::{LogGuard, LogWriter};
use color_eyre::eyre;
use opentelemetry::logs::{LogRecord, Logger, LoggerProvider, Severity};
use opentelemetry::trace::TracerProvider;
use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter};
use opentelemetry_sdk::logs::SdkLogger;
use opentelemetry_sdk::{
    Resource, logs::SdkLoggerProvider, metrics::SdkMeterProvider, trace::SdkTracerProvider,
};
use std::io::{IsTerminal, Write};
use tracing::Subscriber;
use tracing::{Event, Level};
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{EnvFilter, Layer, Registry, fmt};
use tracing_subscriber::{layer::Context, registry::LookupSpan};

const SERVICE_NAME: &str = "my_axum";

/// OTLP exporters for traces, logs and metrics (Tempo, Loki and Mimir on Grafana Cloud).
pub struct OtelProviders {
    tracer: SdkTracerProvider,
    logger: SdkLoggerProvider,
    meter: SdkMeterProvider,
}

impl OtelProviders {
    /// Built only when `OTEL_EXPORTER_OTLP_ENDPOINT` is set; endpoint, headers and
    /// resource attributes come from the standard `OTEL_*` variables.
    pub fn from_env() -> eyre::Result<Option<Self>> {
        if !std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").is_ok_and(|v| !v.is_empty()) {
            return Ok(None);
        }
        let mut resource = Resource::builder();
        if std::env::var("OTEL_SERVICE_NAME").is_err() {
            resource = resource.with_service_name(SERVICE_NAME);
        }
        let resource = resource.build();

        let tracer = SdkTracerProvider::builder()
            .with_batch_exporter(SpanExporter::builder().with_http().build()?)
            .with_resource(resource.clone())
            .build();
        let logger = SdkLoggerProvider::builder()
            .with_batch_exporter(LogExporter::builder().with_http().build()?)
            .with_resource(resource.clone())
            .build();
        let meter = SdkMeterProvider::builder()
            .with_periodic_exporter(MetricExporter::builder().with_http().build()?)
            .with_resource(resource)
            .build();
        opentelemetry::global::set_meter_provider(meter.clone());

        Ok(Some(Self {
            tracer,
            logger,
            meter,
        }))
    }

    /// Flushes whatever is still buffered.
    pub fn shutdown(&self) {
        let _ = self.tracer.shutdown();
        let _ = self.logger.shutdown();
        let _ = self.meter.shutdown();
    }
}

/// Keeps background log-writer threads alive and flushes buffered logs on drop.
pub struct LogGuards(Vec<LogGuard>);

impl LogGuards {
    pub fn dropped(&self) -> u64 {
        self.0.iter().map(LogGuard::dropped).sum()
    }
}

const LOG_CAPACITY: usize = 16_384;

pub fn get_subscriber(
    log_dir: Option<&str>,
    echo_sql: bool,
    otel: Option<&OtelProviders>,
) -> (impl Subscriber + Sync + Send, LogGuards) {
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let env_filter = with_sql_filter(env_filter, echo_sql);

    // Offload console and file I/O off async worker threads.
    let (console_writer, console_guard) = LogWriter::new("console", LOG_CAPACITY, |line| {
        std::io::stdout().lock().write_all(line)
    });
    let mut guards = vec![console_guard];

    // Keep console logs compact for local readability; file logs retain structured details.
    let console_layer = fmt::layer()
        .fmt_fields(fmt::format::JsonFields::new())
        .event_format(LogFormat::Console)
        .with_ansi(std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none())
        .with_writer(console_writer);

    let file_layer = log_dir.map(|dir| {
        let file = tracing_appender::rolling::daily(dir, "app.log");
        let (file_writer, file_guard) = LogWriter::new("file", LOG_CAPACITY, move |line| {
            file.make_writer().write_all(line)
        });
        guards.push(file_guard);
        fmt::layer()
            .fmt_fields(fmt::format::JsonFields::new())
            .event_format(LogFormat::Json)
            .with_ansi(false)
            .with_writer(file_writer)
    });

    let otel_layers = otel.map(|providers| {
        let traces = tracing_opentelemetry::layer()
            .with_tracer(providers.tracer.tracer(SERVICE_NAME))
            .with_filter(tracing_subscriber::filter::LevelFilter::INFO);
        // The exporter's own HTTP client must not feed its logs back into the exporter.
        let logs =
            json_log_layer(providers.logger.logger(SERVICE_NAME)).with_filter(filter_fn(|meta| {
                *meta.level() <= tracing::Level::INFO
                    && !["opentelemetry", "hyper", "h2", "reqwest", "tower"]
                        .iter()
                        .any(|prefix| meta.target().starts_with(prefix))
            }));
        traces.and_then(logs)
    });

    let subscriber = Registry::default()
        .with(env_filter)
        .with(console_layer)
        .with(file_layer)
        .with(otel_layers);

    (subscriber, LogGuards(guards))
}

pub fn with_sql_filter(env_filter: EnvFilter, echo_sql: bool) -> EnvFilter {
    if echo_sql {
        env_filter
            .add_directive("toasty::query=debug".parse().unwrap())
            .add_directive("toasty_driver_postgresql=debug".parse().unwrap())
            .add_directive("toasty_driver_sqlite=debug".parse().unwrap())
    } else {
        env_filter
            .add_directive("toasty::query=off".parse().unwrap())
            .add_directive("toasty_driver_postgresql=off".parse().unwrap())
            .add_directive("toasty_driver_sqlite=off".parse().unwrap())
    }
}

pub fn init_subscriber(subscriber: impl Subscriber + Send + Sync) {
    tracing::subscriber::set_global_default(subscriber).expect("Failed to set global subscriber");
}

// Loki receives the same JSON schema as the rolling file, including request span fields.
pub fn json_log_layer<S: Subscriber + for<'a> LookupSpan<'a>>(logger: SdkLogger) -> impl Layer<S> {
    JsonLogLayer(logger)
}

struct JsonLogLayer(SdkLogger);

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for JsonLogLayer {
    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let now = std::time::SystemTime::now();
        let ts = jiff::Timestamp::try_from(now).unwrap_or_else(|_| jiff::Timestamp::now());
        let row = super::console::log_row(event, ctx.event_scope(event), ts);
        let mut record = self.0.create_log_record();
        record.set_timestamp(now);
        let level = event.metadata().level();
        record.set_severity_text(level.as_str());
        record.set_severity_number(match *level {
            Level::TRACE => Severity::Trace,
            Level::DEBUG => Severity::Debug,
            Level::INFO => Severity::Info,
            Level::WARN => Severity::Warn,
            Level::ERROR => Severity::Error,
        });
        record.set_body(row.to_string().into());
        self.0.emit(record);
    }
}

use serde_json::{Value, json};
use std::fmt;
use tracing::{Event, Subscriber};
use tracing_serde::fields::AsMap;
use tracing_subscriber::{
    fmt::{
        FmtContext, FormatEvent, FormattedFields,
        format::{JsonFields, Writer},
    },
    registry::{LookupSpan, Scope},
};

pub enum LogFormat {
    Console,
    Json,
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> FormatEvent<S, JsonFields> for LogFormat {
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, JsonFields>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let now = jiff::Timestamp::now();
        let row = log_row(event, ctx.event_scope(), now);
        if matches!(self, Self::Json) {
            return writeln!(writer, "{row}");
        }
        let level = event.metadata().level().as_str();
        let source = row["source"].as_str().unwrap_or_default();
        let ansi = writer.has_ansi_escapes();
        let color = |code: &'static str| if ansi { code } else { "" };
        let reset = color("\x1b[0m");
        let cyan = color("\x1b[36m");
        let green = color("\x1b[32m");
        let red = color("\x1b[31m");
        let yellow = color("\x1b[33m");
        let number = color("\x1b[35m");
        let severity = match level {
            "ERROR" => red,
            "WARN" => yellow,
            "INFO" => green,
            _ => cyan,
        };
        let time = now.to_zoned_datetime(jiff::tz::TimeZone::system());
        write!(
            writer,
            "{} {severity}{level}{reset} [{source}] ",
            time.strftime("%FT%T%.3f%:z")
        )?;
        if event.metadata().name() == "api_response" {
            let status = row["status"].as_u64().unwrap_or_default();
            let status_color = match status {
                500.. => red,
                400.. => yellow,
                _ => green,
            };
            write!(
                writer,
                "{cyan}{}{reset} {} {status_color}{status}{reset} ms={number}{:.2}{reset}",
                row["method"].as_str().unwrap_or("-"),
                row["path"].as_str().unwrap_or("-"),
                row["latency_ms"].as_f64().unwrap_or_default()
            )?;
            if !row["err"].is_null() {
                return writeln!(writer, " err={red}{}{reset}", row["err"]);
            }
            return writeln!(
                writer,
                " sql_ms={number}{:.2}{reset} sql_n={number}{}{reset}",
                row["sql_time_ms"].as_f64().unwrap_or_default(),
                row["sql_query_count"]
            );
        }
        write!(
            writer,
            "{}",
            row["message"]
                .as_str()
                .unwrap_or("")
                .replace('\x1b', "\\x1b")
        )?;
        if let Some(fields) = row["fields"].as_object() {
            for (name, value) in fields {
                write!(writer, " {name}={cyan}{value}{reset}")?;
            }
        }
        writeln!(writer)
    }
}

pub(super) fn log_row<S: Subscriber + for<'a> LookupSpan<'a>>(
    event: &Event<'_>,
    scope: Option<Scope<'_, S>>,
    now: jiff::Timestamp,
) -> Value {
    let meta = event.metadata();
    let response = meta.name() == "api_response";
    let mut fields = json!(event.field_map());
    let message = fields
        .as_object_mut()
        .and_then(|f| f.remove("message"))
        .unwrap_or_default();
    let mut request = Value::Null;
    if let Some(scope) = scope {
        for span in scope.from_root() {
            let extensions = span.extensions();
            if let Some(data) = extensions.get::<FormattedFields<JsonFields>>() {
                let values: Value = serde_json::from_str(data).unwrap_or_default();
                if span.name() == "request" && values["request_id"].is_string() {
                    request = values;
                } else {
                    fields[span.name()] = values;
                }
            }
        }
    }
    let level = meta.level().as_str();
    let source = if response { "api" } else { meta.target() };
    let mut row = json!({
        "timestamp": now.strftime("%FT%T%.3fZ").to_string(),
        "level": level, "service": "my_axum", "source": source,
        "message": message, "request_id": request["request_id"], "user_id": request["user_id"], "user_email": request["user_email"]
    });
    if response {
        row["method"] = request["method"].take();
        row["path"] = request["uri"].take();
        row["route"] = request["http.route"].take();
        for name in ["status", "latency_ms", "sql_time_ms", "sql_query_count"] {
            row[name] = fields[name].take();
        }
        row["err"] = if row["status"].as_u64().is_some_and(|s| s >= 500) {
            json!(format!("http_{}", row["status"]))
        } else {
            Value::Null
        };
    } else {
        row["fields"] = fields;
    }

    row
}

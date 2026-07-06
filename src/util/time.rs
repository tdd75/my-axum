use jiff::Timestamp;

pub fn now_rfc3339() -> String {
    format_rfc3339(Timestamp::now())
}

/// Preserve the UTC offset and fractional precision of existing database strings.
/// Expiry queries compare them lexicographically.
pub fn format_rfc3339(timestamp: Timestamp) -> String {
    let format = match timestamp.subsec_nanosecond() {
        0 => "%FT%T+00:00",
        n if n % 1_000_000 == 0 => "%FT%T%.3f+00:00",
        n if n % 1_000 == 0 => "%FT%T%.6f+00:00",
        _ => "%FT%T%.9f+00:00",
    };
    timestamp.strftime(format).to_string()
}

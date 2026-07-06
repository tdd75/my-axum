use jiff::Timestamp;

/// Preserve the existing UTC offset and fractional precision in API responses.
pub fn format_rfc3339(timestamp: Timestamp) -> String {
    let format = match timestamp.subsec_nanosecond() {
        0 => "%FT%T+00:00",
        n if n % 1_000_000 == 0 => "%FT%T%.3f+00:00",
        n if n % 1_000 == 0 => "%FT%T%.6f+00:00",
        _ => "%FT%T%.9f+00:00",
    };
    timestamp.strftime(format).to_string()
}

/// First PostgreSQL microsecond strictly after the cutoff.
pub fn strictly_after(timestamp: Timestamp) -> Timestamp {
    timestamp
        + jiff::SignedDuration::from_nanos(
            1_000 - timestamp.as_nanosecond().rem_euclid(1_000) as i64,
        )
}

/// Last PostgreSQL microsecond strictly before the cutoff.
pub fn strictly_before(timestamp: Timestamp) -> Timestamp {
    timestamp
        - jiff::SignedDuration::from_nanos(
            1 + (timestamp.as_nanosecond() - 1).rem_euclid(1_000) as i64,
        )
}

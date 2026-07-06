use my_axum::util::time::format_rfc3339;

#[test]
fn preserves_api_timestamp_precision_and_offset() {
    for fraction in ["", ".120", ".123400", ".123456700"] {
        let input = format!("2026-01-02T01:02:03{fraction}+07:00");
        assert_eq!(
            format_rfc3339(input.parse().unwrap()),
            format!("2026-01-01T18:02:03{fraction}+00:00")
        );
    }
}

#[test]
fn strict_bounds_use_postgres_microsecond_precision() {
    use my_axum::util::time::{strictly_after, strictly_before};
    let at = jiff::Timestamp::UNIX_EPOCH;
    let microsecond = jiff::SignedDuration::from_micros(1);
    let between = at + jiff::SignedDuration::from_nanos(123);
    assert_eq!(strictly_after(at), at + microsecond);
    assert_eq!(strictly_before(at), at - microsecond);
    assert_eq!(strictly_after(between), at + microsecond);
    assert_eq!(strictly_before(between), at);
}

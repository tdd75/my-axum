use my_axum::util::time::format_rfc3339;

#[test]
fn preserves_database_timestamp_precision_and_offset() {
    for fraction in ["", ".120", ".123400", ".123456700"] {
        let input = format!("2026-01-02T01:02:03{fraction}+07:00");
        assert_eq!(
            format_rfc3339(input.parse().unwrap()),
            format!("2026-01-01T18:02:03{fraction}+00:00")
        );
    }
}

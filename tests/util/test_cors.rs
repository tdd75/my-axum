use my_axum::util::cors::matches_origin_pattern;

#[test]
fn test_cors_origin_pattern_matching() {
    for (origin, pattern, expected) in [
        ("https://example.com", "https://example.com", true),
        ("https://example.com", "https://other.com", false),
        ("https://app.example.com", "*", true),
        ("https://api.example.com", "https://*.example.com", true),
        ("http://app.example.com", "*://*.example.com", true),
        (
            "https://nested.api.example.com",
            "https://*.example.com",
            true,
        ),
        ("https://example.com", "https://*.example.com", false),
        ("https://fakemyapp.com", "https://*.myapp.com", false),
        ("", "https://example.com", false),
        ("https://example.com", "", false),
        ("https://example.com", "example.com", false),
        ("https://example.com", "https://example.*", false),
    ] {
        assert_eq!(
            matches_origin_pattern(origin, pattern),
            expected,
            "origin={origin} pattern={pattern}"
        );
    }
}

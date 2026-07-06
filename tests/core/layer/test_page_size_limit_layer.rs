use axum::http::Uri;
use my_axum::core::layer::page_size_limit_layer::clamp_page_size_in_uri;

#[test]
fn test_clamp_page_size_in_uri_cases() {
    for (input, expected) in [
        (
            "/api/v1/user/?email=test&page=1&page_size=50",
            Some("/api/v1/user/?email=test&page=1&page_size=20"),
        ),
        ("/api/v1/user/?page_size=10", None),
        ("/api/v1/user/", Some("/api/v1/user/?page_size=20")),
        (
            "/api/v1/user/?email=test",
            Some("/api/v1/user/?email=test&page_size=20"),
        ),
        ("/api/v1/user/?page_size=abc", None),
    ] {
        let uri: Uri = input.parse().unwrap();
        let actual = clamp_page_size_in_uri(&uri, 20).map(|u| u.to_string());
        assert_eq!(actual.as_deref(), expected, "input={input}");
    }

    let invalid_enc: Uri = "/api/v1/user/?filter=%E0%A4%A&page_size=50"
        .parse()
        .unwrap();
    assert!(
        clamp_page_size_in_uri(&invalid_enc, 20)
            .unwrap()
            .to_string()
            .contains("page_size=20")
    );
}

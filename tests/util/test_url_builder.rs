use my_axum::util::url::query_param;
use my_axum::util::url_builder::{UrlBuilder, url_decode, url_encode};

#[test]
fn test_url_builder_encoding_and_query_params() {
    let url = UrlBuilder::new("example.com")
        .scheme("https")
        .username("user")
        .password("pass")
        .port(8443)
        .path("/api/v1/users")
        .query("limit=10")
        .fragment("top")
        .build();
    assert_eq!(
        url,
        "https://user:pass@example.com:8443/api/v1/users?limit=10#top"
    );
    assert_eq!(
        UrlBuilder::new("example.com").path("api/v1/users").build(),
        "example.com/api/v1/users"
    );

    assert_eq!(url_encode("hello world"), "hello%20world");
    assert_eq!(url_decode("hello%20world").unwrap(), "hello world");
    assert_eq!(url_decode("hello+world").unwrap(), "hello world");
    assert!(url_decode("hello%").is_err() && url_decode("hello%ZZ").is_err());

    assert_eq!(
        query_param("token=first&to%6Ben=a%2Bb+c", "token").as_deref(),
        Some("a+b c")
    );
    assert_eq!(query_param("other=x", "token"), None);
}

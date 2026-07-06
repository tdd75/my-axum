use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::{Router, middleware, routing::get};
use my_axum::core::layer::lang_layer::{
    RequestLocale, get_accept_language, get_locale_from_query_params, get_request_locale,
    lang_middleware,
};
use tower::ServiceExt;

#[tokio::test]
async fn test_lang_extraction_and_middleware() {
    let mut headers = HeaderMap::new();
    headers.insert(
        "Accept-Language",
        HeaderValue::from_static("vi-VN,vi;q=0.9"),
    );
    assert_eq!(
        get_accept_language(&headers).unwrap().as_deref(),
        Some("vi-VN,vi;q=0.9")
    );

    headers.insert(
        "Accept-Language",
        HeaderValue::from_bytes(&[0xFF, 0xFE]).unwrap(),
    );
    assert_eq!(
        get_accept_language(&headers).unwrap_err().status,
        StatusCode::BAD_REQUEST
    );

    assert_eq!(get_locale_from_query_params(Some("lang=vi")).unwrap(), "vi");

    let request = Request::builder()
        .uri("/test?lang=vi")
        .header("Accept-Language", "en-US,en;q=0.9")
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(get_request_locale(&request).unwrap().as_str(), "vi");

    async fn handler(locale: Option<axum::Extension<RequestLocale>>) -> &'static str {
        if let Some(axum::Extension(locale)) = locale {
            let _ = locale.as_str();
        }
        "ok"
    }
    let app = Router::new()
        .route("/test", get(handler))
        .layer(middleware::from_fn(lang_middleware));

    for request in [
        Request::builder()
            .uri("/test")
            .header("Accept-Language", "en-US,en;q=0.9")
            .body(axum::body::Body::empty())
            .unwrap(),
        Request::builder()
            .uri("/test")
            .body(axum::body::Body::empty())
            .unwrap(),
    ] {
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}

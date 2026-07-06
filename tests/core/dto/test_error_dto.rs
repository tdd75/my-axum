use axum::{http::StatusCode, response::IntoResponse};
use my_axum::core::dto::error_dto::ErrorDTO;
use my_axum::core::runbook::RunbookError;

#[test]
fn test_error_dto_formatting_mapping_and_response() {
    let error = ErrorDTO::new(StatusCode::BAD_REQUEST, "Test error".to_string());
    assert_eq!(format!("{error}"), "<400> Test error");

    let internal = ErrorDTO::map_internal_error("db failed");
    assert_eq!(internal.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(internal.message.contains("db failed"));

    let response = ErrorDTO::new(StatusCode::NOT_FOUND, "Missing".to_string()).into_response();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let from_runbook = ErrorDTO::from(RunbookError::bad_request("invalid args"));
    assert_eq!(
        (from_runbook.status, from_runbook.message.as_str()),
        (StatusCode::BAD_REQUEST, "invalid args")
    );
}

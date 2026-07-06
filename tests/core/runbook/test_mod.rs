use axum::http::StatusCode;

use my_axum::core::runbook::{RunbookError, RunbookExecutionResult, list};

#[test]
fn creates_execution_result() {
    let result = RunbookExecutionResult::new("create-admin", "done");

    assert_eq!(result.name, "create-admin");
    assert_eq!(result.message, "done");
}

#[test]
fn creates_common_runbook_errors() {
    let bad_request = RunbookError::bad_request("invalid args");
    assert_eq!(bad_request.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_request.message, "invalid args");

    let not_found = RunbookError::not_found("missing");
    assert_eq!(not_found.status, StatusCode::NOT_FOUND);

    let unavailable = RunbookError::service_unavailable("offline");
    assert_eq!(unavailable.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn formats_internal_error() {
    let error = RunbookError::internal_error("db failed");

    assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(format!("{error}"), "<500> Internal Server Error: db failed");
}

#[test]
fn lists_available_runbooks_with_metadata() {
    let runbooks = list();

    assert!(runbooks.windows(2).all(|pair| pair[0].name <= pair[1].name));
    assert!(
        runbooks
            .iter()
            .any(|runbook| runbook.name == "change-password")
    );
    assert!(
        runbooks
            .iter()
            .any(|runbook| runbook.name == "create-admin")
    );
    assert!(
        runbooks
            .iter()
            .any(|runbook| runbook.name == "delete-refresh-tokens-by-email")
    );
    assert!(runbooks.iter().all(|runbook| {
        !runbook.name.is_empty()
            && !runbook.description.is_empty()
            && !runbook.usage.is_empty()
            && runbook.args.iter().all(|arg| {
                arg.flag.starts_with("--")
                    && !arg.label.is_empty()
                    && (arg.default.is_some() || arg.placeholder.is_some())
            })
    }));
    assert!(
        runbooks
            .iter()
            .find(|runbook| runbook.name == "restore-db")
            .unwrap()
            .dangerous
    );
    assert!(
        runbooks
            .iter()
            .find(|runbook| runbook.name == "create-admin")
            .unwrap()
            .args
            .iter()
            .any(|arg| arg.flag == "--email"
                && arg.required
                && arg.default == Some("admin@example.com"))
    );
}

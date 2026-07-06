use axum::http::StatusCode;
use my_axum::core::runbook::{RunbookError, RunbookExecutionResult, list};

#[test]
fn test_runbook_types_errors_and_registry_metadata() {
    let result = RunbookExecutionResult::new("create-admin", "done");
    assert_eq!(
        (result.name, result.message.as_str()),
        ("create-admin", "done")
    );

    assert_eq!(
        RunbookError::bad_request("invalid").status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        RunbookError::not_found("missing").status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        RunbookError::service_unavailable("offline").status,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let internal = RunbookError::internal_error("db failed");
    assert_eq!(internal.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        format!("{internal}"),
        "<500> Internal Server Error: db failed"
    );

    let runbooks = list();
    assert!(runbooks.windows(2).all(|p| p[0].name <= p[1].name));
    for required in [
        "change-password",
        "create-admin",
        "delete-refresh-tokens-by-email",
    ] {
        assert!(runbooks.iter().any(|r| r.name == required));
    }
    assert!(runbooks.iter().all(|r| {
        !r.name.is_empty()
            && !r.description.is_empty()
            && !r.usage.is_empty()
            && r.args.iter().all(|a| {
                a.flag.starts_with("--")
                    && !a.label.is_empty()
                    && (a.default.is_some() || a.placeholder.is_some())
            })
    }));
    assert!(
        runbooks
            .iter()
            .find(|r| r.name == "restore-db")
            .unwrap()
            .dangerous
    );
    assert!(
        runbooks
            .iter()
            .find(|r| r.name == "create-admin")
            .unwrap()
            .args
            .iter()
            .any(|a| a.flag == "--email" && a.required && a.default == Some("admin@example.com"))
    );
}

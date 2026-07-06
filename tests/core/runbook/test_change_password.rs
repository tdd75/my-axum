use jiff::{SignedDuration, Timestamp};
use my_axum::{
    constant::ROLE_ADMIN,
    core::{context::Context, runbook},
    model::{auth::refresh_token::RefreshToken, user::User},
    util::{auth::password::verify_password, time::format_rfc3339},
};
use uuid::Uuid;

use crate::setup::app::TestApp;

#[tokio::test]
async fn change_password_updates_hash_verifies_email_and_revokes_sessions() {
    let test_app = TestApp::spawn_db_only().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    let user = my_axum::repository::user_repository::create(
        &context,
        User {
            email: "admin@example.com".to_string(),
            password: String::new(),
            email_verified_at: None,
            role: ROLE_ADMIN.to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    my_axum::repository::auth::refresh_token_repository::create(
        &context,
        RefreshToken {
            id: Uuid::nil(),
            user_id: user.id,
            token: "active_token".to_string(),
            session_id: None,
            expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            created_at: None,
            user: toasty::Deferred::default(),
            device_info: None,
            ip_address: None,
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();

    let result = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "change-password",
        &[
            "--email".to_string(),
            "  Admin@Example.com  ".to_string(),
            "--password".to_string(),
            "NewPass123!".to_string(),
        ],
    )
    .await
    .unwrap();
    assert_eq!(result.name, "change-password");
    assert!(result.message.contains("admin@example.com"));

    let mut db = test_app.db.clone();
    let updated = User::all().exec(&mut db).await.unwrap();
    assert_eq!(updated.len(), 1);
    assert!(updated[0].email_verified_at.is_some());
    assert!(
        verify_password("NewPass123!", &updated[0].password)
            .await
            .is_ok()
    );

    let tokens = RefreshToken::all().exec(&mut db).await.unwrap();
    assert!(tokens.is_empty());
}

#[tokio::test]
async fn change_password_rejects_missing_user_and_invalid_args() {
    let test_app = TestApp::spawn_db_only().await;

    let not_found = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "change-password",
        &[
            "--email".to_string(),
            "missing@example.com".to_string(),
            "--password".to_string(),
            "NewPass123!".to_string(),
        ],
    )
    .await
    .unwrap_err();
    assert!(not_found.to_string().contains("User not found"));

    let weak = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "change-password",
        &[
            "--email".to_string(),
            "missing@example.com".to_string(),
            "--password".to_string(),
            "short".to_string(),
        ],
    )
    .await
    .unwrap_err();
    assert!(weak.to_string().contains("8 characters"));

    let missing_password = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "change-password",
        &["--email".to_string(), "missing@example.com".to_string()],
    )
    .await
    .unwrap_err();
    assert!(missing_password.to_string().contains("--password"));
}

#[tokio::test]
async fn account_runbooks_reject_ambiguous_or_incomplete_credentials() {
    let app = TestApp::spawn_db_only().await;
    for name in ["change-password", "create-admin"] {
        for (args, expected) in [
            (
                "--email=a@example.com --email b@example.com",
                "Duplicate --email",
            ),
            (
                "--email a@example.com --email=b@example.com",
                "Duplicate --email",
            ),
            ("--password=one --password two", "Duplicate --password"),
            ("--password one --password=two", "Duplicate --password"),
            ("--email", "Missing value for --email"),
            ("--password", "Missing value for --password"),
            ("--email= --password=value", "Missing value for --email"),
            ("--email=invalid --password=value", "valid email address"),
            ("--password=value", "Missing required argument: --email"),
            ("--unknown", "Usage:"),
        ] {
            let args = args
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>();
            let error = runbook::run_with_db(&app.setting, app.db.clone(), name, &args)
                .await
                .unwrap_err();
            assert!(error.to_string().contains(expected), "{name}: {error}");
        }
    }
}

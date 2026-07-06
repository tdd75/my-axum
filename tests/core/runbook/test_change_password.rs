use crate::setup::app::TestApp;
use jiff::{SignedDuration, Timestamp};
use my_axum::{
    constant::ROLE_ADMIN,
    core::{context::Context, runbook},
    model::{auth::refresh_token::RefreshToken, user::User},
    repository::{
        auth::refresh_token_repository::{self, NewRefreshToken},
        user_repository::{self, NewUser},
    },
    util::auth::password::verify_password,
};

#[tokio::test]
async fn test_change_password_runbook_and_credential_arg_validation() {
    let test_app = TestApp::spawn_db_only().await;
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user = user_repository::create(
            &context,
            NewUser {
                email: "admin@example.com".to_string(),
                role: ROLE_ADMIN.to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        refresh_token_repository::create(
            &context,
            NewRefreshToken {
                user_id: user.id,
                token: "active_token".to_string(),
                expires_at: Timestamp::now() + SignedDuration::from_hours(1),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }

    // Updates password hash, verifies email, and revokes sessions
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
    assert!(updated[0].email_verified_at.is_some());
    assert!(
        verify_password("NewPass123!", &updated[0].password)
            .await
            .is_ok()
    );
    assert!(RefreshToken::all().exec(&mut db).await.unwrap().is_empty());

    // Missing user, weak password, missing password
    for (args, expected) in [
        (
            vec![
                "--email",
                "missing@example.com",
                "--password",
                "NewPass123!",
            ],
            "User not found",
        ),
        (
            vec!["--email", "missing@example.com", "--password", "short"],
            "8 characters",
        ),
        (vec!["--email", "missing@example.com"], "--password"),
    ] {
        let args: Vec<String> = args.into_iter().map(String::from).collect();
        let err = runbook::run_with_db(
            &test_app.setting,
            test_app.db.clone(),
            "change-password",
            &args,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains(expected));
    }

    // Ambiguous / incomplete flags across account runbooks
    for name in ["change-password", "create-admin"] {
        for (raw, expected) in [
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
            let args: Vec<String> = raw.split_whitespace().map(String::from).collect();
            let err = runbook::run_with_db(&test_app.setting, test_app.db.clone(), name, &args)
                .await
                .unwrap_err();
            assert!(err.to_string().contains(expected), "{name}: {err}");
        }
    }
}

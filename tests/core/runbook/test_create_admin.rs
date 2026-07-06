use crate::setup::app::TestApp;
use my_axum::{
    constant::{ROLE_ADMIN, ROLE_USER},
    core::{context::Context, runbook},
    model::user::User,
    repository::user_repository::{self, NewUser},
};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

#[tokio::test]
async fn test_create_admin_runbook_flows_and_validation() {
    let test_app = TestApp::spawn_db_only().await;

    // 1. Creates passwordless admin & is idempotent
    let first = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "  Owner@Example.com  "]),
    )
    .await
    .unwrap();
    assert_eq!(first.name, "create-admin");
    assert!(first.message.contains("owner@example.com"));

    let second = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email=owner@example.com"]),
    )
    .await
    .unwrap();
    assert!(second.message.contains("already an admin"));

    // 2. Preserves existing admin, promotes verified user, replaces unverified squatter
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        for new_user in [
            NewUser {
                email: "existing@example.com".to_string(),
                password: "existing_hash".to_string(),
                role: ROLE_ADMIN.to_string(),
                ..Default::default()
            },
            NewUser {
                email: "verified@example.com".to_string(),
                password: "verified_hash".to_string(),
                email_verified_at: Some("2026-01-01T00:00:00Z".parse().unwrap()),
                role: ROLE_USER.to_string(),
                ..Default::default()
            },
            NewUser {
                email: "squatted@example.com".to_string(),
                password: "stranger_hash".to_string(),
                role: ROLE_USER.to_string(),
                ..Default::default()
            },
        ] {
            user_repository::create(&context, new_user).await.unwrap();
        }
        context.commit().await.unwrap();
    }

    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "existing@example.com"]),
    )
    .await
    .unwrap();
    let promoted = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "verified@example.com"]),
    )
    .await
    .unwrap();
    assert!(promoted.message.contains("Promoted"));
    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "squatted@example.com"]),
    )
    .await
    .unwrap();

    // 3. Sets password & verifies when --password provided; rejects duplicate password & weak password
    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "withpass@example.com", "--password", "Admin123!"]),
    )
    .await
    .unwrap();
    let dup_pw = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "withpass@example.com", "--password", "Other123!"]),
    )
    .await
    .unwrap_err();
    assert!(dup_pw.to_string().contains("change-password"));

    let weak_pw = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &args(&["--email", "weak@example.com", "--password", "weak"]),
    )
    .await
    .unwrap_err();
    assert!(weak_pw.to_string().contains("8 characters"));

    // Verify DB states
    let mut db = test_app.db.clone();
    let users = User::all().exec(&mut db).await.unwrap();
    let by_email = |email: &str| users.iter().find(|u| u.email == email).unwrap();
    assert!(by_email("owner@example.com").password.is_empty());
    assert_eq!(by_email("existing@example.com").password, "existing_hash");
    assert_eq!(by_email("verified@example.com").role, ROLE_ADMIN);
    assert_eq!(by_email("verified@example.com").password, "verified_hash");
    assert_eq!(by_email("squatted@example.com").role, ROLE_ADMIN);
    assert!(by_email("squatted@example.com").password.is_empty());
    let withpass = by_email("withpass@example.com");
    assert!(withpass.email_verified_at.is_some());
    assert!(
        my_axum::util::auth::password::verify_password("Admin123!", &withpass.password)
            .await
            .is_ok()
    );

    // 4. Invalid arguments
    for invalid in [
        args(&[]),
        args(&["--email"]),
        args(&["--email", "   "]),
        args(&["--email", "not-an-email"]),
        args(&["--email", "owner@example.com", "--extra"]),
    ] {
        let err = runbook::run_with_db(
            &test_app.setting,
            test_app.db.clone(),
            "create-admin",
            &invalid,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("--email"));
    }
}

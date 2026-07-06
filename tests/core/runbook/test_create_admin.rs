use my_axum::{
    constant::{ROLE_ADMIN, ROLE_USER},
    core::{context::Context, runbook},
    model::user::User,
};
use uuid::Uuid;

use crate::setup::app::TestApp;

fn email_args(email: &str) -> Vec<String> {
    vec!["--email".to_string(), email.to_string()]
}

#[tokio::test]
async fn create_admin_creates_passwordless_admin_and_is_idempotent() {
    let test_app = TestApp::spawn_db_only().await;

    let first = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &email_args("  Owner@Example.com  "),
    )
    .await
    .unwrap();
    assert_eq!(first.name, "create-admin");
    assert!(first.message.contains("owner@example.com"));

    let second = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &["--email=owner@example.com".to_string()],
    )
    .await
    .unwrap();
    assert!(second.message.contains("already an admin"));

    let mut db = test_app.db.clone();
    let users = User::all().exec(&mut db).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].email, "owner@example.com");
    assert_eq!(users[0].role, ROLE_ADMIN);
    // No password and unverified: the owner claims it through Google or a reset code.
    assert!(users[0].password.is_empty());
    assert!(users[0].email_verified_at.is_none());
}

#[tokio::test]
async fn create_admin_preserves_existing_admin() {
    let test_app = TestApp::spawn_db_only().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    my_axum::repository::user_repository::create(
        &context,
        User {
            email: "owner@example.com".to_string(),
            password: "existing_hash".to_string(),
            first_name: Some("Existing".to_string()),
            id: Uuid::nil(),
            role: ROLE_ADMIN.to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();

    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &email_args("owner@example.com"),
    )
    .await
    .unwrap();

    let mut db = test_app.db.clone();
    let users = User::all().exec(&mut db).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].password, "existing_hash");
    assert_eq!(users[0].role, ROLE_ADMIN);
}

#[tokio::test]
async fn create_admin_promotes_existing_verified_user() {
    let test_app = TestApp::spawn_db_only().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    my_axum::repository::user_repository::create(
        &context,
        User {
            email: "verified@example.com".to_string(),
            password: "existing_hash".to_string(),
            email_verified_at: Some("2026-01-01T00:00:00Z".to_string()),
            role: ROLE_USER.to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();

    let result = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &email_args("verified@example.com"),
    )
    .await
    .unwrap();
    assert!(result.message.contains("Promoted"));

    let mut db = test_app.db.clone();
    let users = User::all().exec(&mut db).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].role, ROLE_ADMIN);
    assert_eq!(users[0].password, "existing_hash");
}

#[tokio::test]
async fn create_admin_replaces_unverified_non_admin_user() {
    let test_app = TestApp::spawn_db_only().await;
    let context = Context::builder(test_app.begin_transaction().await).build();

    my_axum::repository::user_repository::create(
        &context,
        User {
            email: "squatted@example.com".to_string(),
            password: "stranger_password_hash".to_string(),
            email_verified_at: None,
            role: ROLE_USER.to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();

    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &email_args("squatted@example.com"),
    )
    .await
    .unwrap();

    let mut db = test_app.db.clone();
    let users = User::all().exec(&mut db).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].role, ROLE_ADMIN);
    assert!(users[0].password.is_empty());
    assert!(users[0].email_verified_at.is_none());
}

#[tokio::test]
async fn create_admin_validates_arguments_and_email() {
    let test_app = TestApp::spawn_db_only().await;

    for args in [
        vec![],
        vec!["--email".to_string()],
        vec!["--email".to_string(), "   ".to_string()],
        vec!["--email".to_string(), "not-an-email".to_string()],
        vec![
            "--email".to_string(),
            "owner@example.com".to_string(),
            "--extra".to_string(),
        ],
    ] {
        let error = runbook::run_with_db(
            &test_app.setting,
            test_app.db.clone(),
            "create-admin",
            &args,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("--email"));
    }
}

#[tokio::test]
async fn create_admin_sets_password_and_verifies_when_provided() {
    let test_app = TestApp::spawn_db_only().await;

    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &[
            "--email".to_string(),
            "owner@example.com".to_string(),
            "--password".to_string(),
            "Admin123!".to_string(),
        ],
    )
    .await
    .unwrap();

    let mut db = test_app.db.clone();
    let users = User::all().exec(&mut db).await.unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].role, ROLE_ADMIN);
    assert!(users[0].email_verified_at.is_some());
    assert!(
        my_axum::util::auth::password::verify_password("Admin123!", &users[0].password)
            .await
            .is_ok()
    );

    let error = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &[
            "--email".to_string(),
            "owner@example.com".to_string(),
            "--password".to_string(),
            "Other123!".to_string(),
        ],
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("change-password"));
}

#[tokio::test]
async fn create_admin_rejects_weak_password() {
    let test_app = TestApp::spawn_db_only().await;

    let error = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &[
            "--email".to_string(),
            "owner@example.com".to_string(),
            "--password".to_string(),
            "weak".to_string(),
        ],
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("8 characters"));
}

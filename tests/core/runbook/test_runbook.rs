use jiff::{SignedDuration, Timestamp};
use my_axum::core::runbook;
use my_axum::util::time::format_rfc3339;
use uuid::Uuid;

use crate::setup::app::TestApp;

#[tokio::test]
async fn test_runbook_rejects_unknown_names() {
    let test_app = TestApp::spawn_db_only().await;

    let error = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "missing-runbook",
        &[],
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("Unknown runbook"));
}

#[tokio::test]
async fn create_admin_executes_with_email_argument() {
    let test_app = TestApp::spawn_db_only().await;

    let result = runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &["--email".to_string(), "owner@example.com".to_string()],
    )
    .await
    .unwrap();

    assert_eq!(result.name, "create-admin");
    assert!(result.message.contains("owner@example.com"));
}

#[tokio::test]
async fn delete_refresh_tokens_by_email_validates_arguments() {
    let test_app = TestApp::spawn_db_only().await;

    let error = runbook::run(
        &test_app.setting,
        "delete-refresh-tokens-by-email",
        &["--email".to_string()],
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("Missing value"));
}

#[tokio::test]
async fn delete_refresh_tokens_by_email_removes_only_target_users_tokens() {
    let test_app = TestApp::spawn_db_only().await;
    let context =
        my_axum::core::context::Context::builder(test_app.begin_transaction().await).build();

    let target_user = my_axum::repository::user_repository::create(
        &context,
        my_axum::model::user::User {
            email_verified_at: None,
            google_linked_at: None,
            disabled_at: None,
            storage_quota_bytes: None,
            avatar: None,
            email: "target@example.com".to_string(),
            password: "hashed".to_string(),
            id: Uuid::nil(),
            created_at: None,
            updated_at: None,
            created_user_id: None,
            updated_user_id: None,
            role: "user".to_string(),
            password_reset_tokens: toasty::Deferred::default(),
            refresh_tokens: toasty::Deferred::default(),
            phone: None,
            first_name: None,
            last_name: None,
            display_name: None,
        },
    )
    .await
    .unwrap();
    let other_user = my_axum::repository::user_repository::create(
        &context,
        my_axum::model::user::User {
            email_verified_at: None,
            google_linked_at: None,
            disabled_at: None,
            storage_quota_bytes: None,
            avatar: None,
            email: "other@example.com".to_string(),
            password: "hashed".to_string(),
            id: Uuid::nil(),
            created_at: None,
            updated_at: None,
            created_user_id: None,
            updated_user_id: None,
            role: "user".to_string(),
            password_reset_tokens: toasty::Deferred::default(),
            refresh_tokens: toasty::Deferred::default(),
            phone: None,
            first_name: None,
            last_name: None,
            display_name: None,
        },
    )
    .await
    .unwrap();

    for token in ["target_token_1", "target_token_2"] {
        my_axum::repository::auth::refresh_token_repository::create(
            &context,
            my_axum::model::auth::refresh_token::RefreshToken {
                user_id: target_user.id,
                token: token.to_string(),
                session_id: None,
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
                id: Uuid::nil(),
                created_at: None,

                user: toasty::Deferred::default(),
                device_info: None,
                ip_address: None,
            },
        )
        .await
        .unwrap();
    }
    my_axum::repository::auth::refresh_token_repository::create(
        &context,
        my_axum::model::auth::refresh_token::RefreshToken {
            user_id: other_user.id,
            token: "other_token".to_string(),
            session_id: None,
            expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            id: Uuid::nil(),
            created_at: None,

            user: toasty::Deferred::default(),
            device_info: None,
            ip_address: None,
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();

    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "delete-refresh-tokens-by-email",
        &["--email".to_string(), "target@example.com".to_string()],
    )
    .await
    .unwrap();

    let mut db = test_app.db.clone();
    let target_tokens = my_axum::model::auth::refresh_token::RefreshToken::all()
        .filter(
            my_axum::model::auth::refresh_token::RefreshToken::fields()
                .user_id()
                .eq(target_user.id),
        )
        .exec(&mut db)
        .await
        .unwrap();
    let other_tokens = my_axum::model::auth::refresh_token::RefreshToken::all()
        .filter(
            my_axum::model::auth::refresh_token::RefreshToken::fields()
                .user_id()
                .eq(other_user.id),
        )
        .exec(&mut db)
        .await
        .unwrap();

    assert!(target_tokens.is_empty());
    assert_eq!(other_tokens.len(), 1);
}

#[tokio::test]
async fn backup_runbook_requires_backup_bucket() {
    let test_app = crate::setup::app::TestApp::spawn_db_only().await;
    let mut setting = test_app.setting.clone();
    setting.backup_bucket = None;

    let error =
        my_axum::core::runbook::run_with_db(&setting, test_app.db.clone(), "backup-db", &[])
            .await
            .unwrap_err();

    assert!(error.message.contains("BACKUP_S3_BUCKET"));
}

#[tokio::test]
async fn search_users_filters_case_insensitively_and_paginates() {
    let test_app = TestApp::spawn_db_only().await;
    let context =
        my_axum::core::context::Context::builder(test_app.begin_transaction().await).build();

    for (email, role) in [
        ("zeta@example.com", "user"),
        ("alpha@example.com", "admin"),
        ("alpine@example.com", "user"),
    ] {
        my_axum::repository::user_repository::create(
            &context,
            my_axum::model::user::User {
                email: email.to_string(),
                role: role.to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    context.commit().await.unwrap();

    let (users, total) = runbook::search_users_with_db(test_app.db.clone(), "ALP", 1)
        .await
        .unwrap();
    assert_eq!(total, 2);
    assert_eq!(
        users,
        vec![("alpha@example.com".to_string(), "admin".to_string())]
    );
}

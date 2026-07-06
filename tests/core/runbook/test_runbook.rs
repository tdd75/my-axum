use crate::setup::app::TestApp;
use jiff::{SignedDuration, Timestamp};
use my_axum::{
    core::{context::Context, runbook},
    model::auth::refresh_token::RefreshToken,
    repository::{
        auth::refresh_token_repository::{self, NewRefreshToken},
        user_repository::{self, NewUser},
    },
};

#[tokio::test]
async fn test_runbook_dispatch_refresh_cleanup_backup_and_user_search() {
    let test_app = TestApp::spawn_db_only().await;

    // Unknown runbook, missing arg validation, missing backup bucket
    assert!(
        runbook::run_with_db(
            &test_app.setting,
            test_app.db.clone(),
            "missing-runbook",
            &[]
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("Unknown runbook")
    );
    assert!(
        runbook::run(
            &test_app.setting,
            "delete-refresh-tokens-by-email",
            &["--email".to_string()],
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("Missing value")
    );
    let mut no_backup = test_app.setting.clone();
    no_backup.backup_bucket = None;
    assert!(
        runbook::run_with_db(&no_backup, test_app.db.clone(), "backup-db", &[])
            .await
            .unwrap_err()
            .message
            .contains("BACKUP_S3_BUCKET")
    );

    // Seed users + refresh tokens, delete only target user's tokens, and test user search
    let (target_id, other_id) = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        let target = user_repository::create(
            &context,
            NewUser {
                email: "alpha@example.com".to_string(),
                password: "hashed".to_string(),
                role: "admin".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let other = user_repository::create(
            &context,
            NewUser {
                email: "alpine@example.com".to_string(),
                password: "hashed".to_string(),
                role: "user".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        user_repository::create(
            &context,
            NewUser {
                email: "zeta@example.com".to_string(),
                role: "user".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        for (uid, tok) in [(target.id, "t1"), (target.id, "t2"), (other.id, "o1")] {
            refresh_token_repository::create(
                &context,
                NewRefreshToken {
                    user_id: uid,
                    token: tok.to_string(),
                    expires_at: Timestamp::now() + SignedDuration::from_hours(1),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
        context.commit().await.unwrap();
        (target.id, other.id)
    };

    runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "delete-refresh-tokens-by-email",
        &["--email".to_string(), "alpha@example.com".to_string()],
    )
    .await
    .unwrap();

    let mut db = test_app.db.clone();
    let target_tokens = RefreshToken::all()
        .filter(RefreshToken::fields().user_id().eq(target_id))
        .exec(&mut db)
        .await
        .unwrap();
    let other_tokens = RefreshToken::all()
        .filter(RefreshToken::fields().user_id().eq(other_id))
        .exec(&mut db)
        .await
        .unwrap();
    assert!(target_tokens.is_empty());
    assert_eq!(other_tokens.len(), 1);

    let (users, total) = runbook::search_users_with_db(test_app.db.clone(), "ALP", 1)
        .await
        .unwrap();
    assert_eq!(total, 2);
    assert_eq!(
        users,
        vec![("alpha@example.com".to_string(), "admin".to_string())]
    );
}

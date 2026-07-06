use crate::setup::app::TestApp;
use jiff::{SignedDuration, Timestamp};
use my_axum::{
    core::context::Context,
    repository::{
        auth::refresh_token_repository::{
            self, NewRefreshToken, RefreshTokenFilter, RefreshTokenSearchParams,
        },
        user_repository::{self, NewUser},
    },
    task::auth_task::clean_expired_tokens,
};

#[tokio::test]
async fn test_clean_expired_tokens_flow() -> color_eyre::Result<()> {
    let test_app = TestApp::spawn_db_only().await;

    // Empty database succeeds cleanly
    clean_expired_tokens(test_app.db.clone()).await?;

    // Seed two users with >100 expired tokens (batch processing) plus valid tokens
    let context = Context::builder(test_app.begin_transaction().await).build();
    let mut user_ids = Vec::new();
    for idx in 1..=2 {
        let user = user_repository::create(
            &context,
            NewUser {
                email: format!("clean_{idx}@example.com"),
                password: "password123@".to_string(),
                role: "user".to_string(),
                ..Default::default()
            },
        )
        .await?;
        user_ids.push(user.id);
        refresh_token_repository::create(
            &context,
            NewRefreshToken {
                user_id: user.id,
                token: format!("valid_{idx}"),
                session_id: None,
                device_info: Some("Device".to_string()),
                ip_address: Some("127.0.0.1".to_string()),
                expires_at: Timestamp::now() + SignedDuration::from_hours(24),
            },
        )
        .await?;
    }

    for i in 1..=110 {
        refresh_token_repository::create(
            &context,
            NewRefreshToken {
                user_id: user_ids[i % 2],
                token: format!("expired_{i:03}"),
                session_id: None,
                device_info: None,
                ip_address: None,
                expires_at: Timestamp::now() - SignedDuration::from_secs(i as i64),
            },
        )
        .await?;
    }
    context.commit().await?;

    // First run deletes all expired tokens across batches; second run is a no-op
    clean_expired_tokens(test_app.db.clone()).await?;
    clean_expired_tokens(test_app.db.clone()).await?;

    let context = Context::builder(test_app.begin_transaction().await).build();
    for user_id in user_ids {
        let (tokens, count) = refresh_token_repository::search(
            &context,
            &RefreshTokenSearchParams {
                filter: RefreshTokenFilter {
                    user_id: Some(user_id),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .await?;
        assert_eq!(count, 1);
        assert!(tokens[0].token.starts_with("valid_"));
        assert!(tokens[0].expires_at > Timestamp::now());
    }

    Ok(())
}

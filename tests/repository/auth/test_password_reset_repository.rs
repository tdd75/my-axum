#[cfg(test)]
mod password_reset_repository_tests {
    use jiff::{SignedDuration, Timestamp};
    use my_axum::core::context::Context;
    use my_axum::dto::user_dto::UserCreateDTO;
    use my_axum::repository::auth::password_reset_repository;
    use my_axum::use_case::user::create_user_use_case;
    use my_axum::util::time::{format_rfc3339, now_rfc3339};
    use uuid::Uuid;

    use crate::setup::app::TestApp;

    async fn create_test_user(context: &Context) -> Uuid {
        let dto = UserCreateDTO {
            email: format!("test{}@example.com", Uuid::new_v4()),
            password: "password123@".to_string(),
            first_name: Some("Test".to_string()),
            last_name: Some("User".to_string()),
            phone: None,
            role: None,
        };
        create_user_use_case::execute(context, dto)
            .await
            .unwrap()
            .data
            .id
    }

    #[tokio::test]
    async fn test_create_password_reset_token() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        let created = password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "test_token_123".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        assert!(!created.id.is_nil());
        assert_eq!(created.user_id, user_id);
        assert_eq!(created.token, "test_token_123");
        assert_eq!(created.retry_count, 0);
        assert!(created.created_at.is_some());
    }

    #[tokio::test]
    async fn test_find_by_token_success() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "find_me_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        let found = password_reset_repository::find_by_token(&context, "find_me_token")
            .await
            .unwrap();

        assert!(found.is_some());
        let token = found.unwrap();
        assert_eq!(token.token, "find_me_token");
        assert_eq!(token.user_id, user_id);
    }

    #[tokio::test]
    async fn test_find_by_token_not_found() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();

        let found = password_reset_repository::find_by_token(&context, "non_existent_token")
            .await
            .unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    async fn test_update_password_reset_token() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        let created = password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "update_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        let updated = password_reset_repository::update(
            &context,
            created.id,
            password_reset_repository::PasswordResetTokenChangeset::default().retry_count(3),
        )
        .await
        .unwrap();
        assert_eq!(updated.retry_count, 3);
    }

    #[tokio::test]
    async fn test_delete_password_reset_token() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        let created = password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "delete_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        password_reset_repository::delete(&context, created)
            .await
            .unwrap();

        let found = password_reset_repository::find_by_token(&context, "delete_token")
            .await
            .unwrap();
        assert!(found.is_none());
    }

    #[tokio::test]
    async fn test_delete_expired_tokens() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "expired_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() - SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();
        password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "valid_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        password_reset_repository::delete_by_expires_at_before(
            &context,
            &my_axum::util::time::now_rfc3339(),
        )
        .await
        .unwrap();

        assert!(
            password_reset_repository::find_by_token(&context, "expired_token")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            password_reset_repository::find_by_token(&context, "valid_token")
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn test_delete_by_user_id() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        for token in ["token1", "token2"] {
            password_reset_repository::create(
                &context,
                password_reset_repository::NewPasswordResetToken {
                    user_id,
                    token: token.to_string(),
                    expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
                },
            )
            .await
            .unwrap();
        }

        password_reset_repository::delete_by_user_id(&context, user_id)
            .await
            .unwrap();

        assert!(
            password_reset_repository::find_by_token(&context, "token1")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            password_reset_repository::find_by_token(&context, "token2")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn test_delete_by_user_id_different_users() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user1_id = create_test_user(&context).await;
        let user2_id = create_test_user(&context).await;

        password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id: user1_id,
                token: "user1_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();
        password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id: user2_id,
                token: "user2_token".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        password_reset_repository::delete_by_user_id(&context, user1_id)
            .await
            .unwrap();

        assert!(
            password_reset_repository::find_by_token(&context, "user1_token")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            password_reset_repository::find_by_token(&context, "user2_token")
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn test_create_sets_created_at() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;

        let created = password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "created_at_test".to_string(),
                expires_at: format_rfc3339(Timestamp::now() + SignedDuration::from_hours(1)),
            },
        )
        .await
        .unwrap();

        assert!(created.created_at.is_some());
        let _now = now_rfc3339();
    }

    #[tokio::test]
    async fn test_delete_expired_with_no_expired_tokens() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        password_reset_repository::delete_by_expires_at_before(
            &context,
            &my_axum::util::time::now_rfc3339(),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn test_delete_by_user_id_with_no_tokens() {
        let test_app = TestApp::spawn_app().await;
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user_id = create_test_user(&context).await;
        password_reset_repository::delete_by_user_id(&context, user_id)
            .await
            .unwrap();
    }
}

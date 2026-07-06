use async_trait::async_trait;
use color_eyre::eyre;
use jiff::{SignedDuration, Timestamp};
use my_axum::{
    core::{
        r#async::{
            ConcreteTaskHandler, TaskEvent, TaskType,
            messaging::{MessageProducer, TaskHandler},
        },
        context::Context,
    },
    repository::{
        auth::refresh_token_repository::{self, NewRefreshToken, RefreshTokenSearchParams},
        user_repository::{self, NewUser},
    },
    util::auth::password::hash_password_string,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::setup::app::TestApp;

#[derive(Clone, Default)]
struct MockProducer {
    published_events: Arc<Mutex<Vec<TaskEvent>>>,
}

#[async_trait]
impl MessageProducer for MockProducer {
    async fn publish_event_json(
        &self,
        event_json: &str,
        _destination: Option<&str>,
    ) -> color_eyre::Result<()> {
        let event: TaskEvent = serde_json::from_str(event_json)
            .map_err(|e| eyre::eyre!("Failed to deserialize event: {e}"))?;
        self.published_events.lock().unwrap().push(event);
        Ok(())
    }
}

#[tokio::test]
async fn test_concrete_task_handler_dispatches_tasks() {
    let app = TestApp::spawn_db_only().await;
    let mock_producer = MockProducer::default();
    let handler = ConcreteTaskHandler::new(
        app.db.clone(),
        Arc::new(Box::new(mock_producer.clone())),
        None,
        None,
    )
    .unwrap();

    // Cleanup on empty DB succeeds
    handler
        .handle_task(&TaskEvent::new(TaskType::CleanupExpiredToken))
        .await
        .unwrap();

    // Seed user with one expired and one valid token
    let user_id = {
        let context = Context::builder(app.begin_transaction().await).build();
        let user = user_repository::create(
            &context,
            NewUser {
                email: "taskuser@example.com".to_string(),
                password: hash_password_string("password123@").await.unwrap(),
                first_name: Some("Task".to_string()),
                last_name: Some("User".to_string()),
                role: "user".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        for (token, expires_at) in [
            (
                "expired_token",
                Timestamp::now() - SignedDuration::from_hours(24),
            ),
            (
                "valid_token",
                Timestamp::now() + SignedDuration::from_hours(24),
            ),
        ] {
            refresh_token_repository::create(
                &context,
                NewRefreshToken {
                    user_id: user.id,
                    token: token.to_string(),
                    expires_at,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
        context.commit().await.unwrap();
        user.id
    };

    // Cleanup removes only expired tokens
    handler
        .handle_task(&TaskEvent::new(TaskType::CleanupExpiredToken))
        .await
        .unwrap();
    {
        let context = Context::builder(app.begin_transaction().await).build();
        let (tokens, _) =
            refresh_token_repository::search(&context, &RefreshTokenSearchParams::default())
                .await
                .unwrap();
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].token, "valid_token");
    }

    // ProcessUserRegistration queues welcome email for existing user, fails for missing
    handler
        .handle_task(&TaskEvent::new(TaskType::ProcessUserRegistration {
            user_id,
            locale: "en".to_string(),
        }))
        .await
        .unwrap();
    let published = mock_producer.published_events.lock().unwrap().clone();
    assert_eq!(published.len(), 1);
    assert!(matches!(
        &published[0].task,
        TaskType::SendEmail { to, subject, .. } if to == "taskuser@example.com" && subject.contains("Welcome")
    ));

    let missing_err = handler
        .handle_task(&TaskEvent::new(TaskType::ProcessUserRegistration {
            user_id: Uuid::from_u128(99999),
            locale: "en".to_string(),
        }))
        .await
        .unwrap_err();
    assert!(missing_err.to_string().contains("User not found"));

    // SendEmail without mailer returns clear error
    let mail_err = handler
        .handle_task(&TaskEvent::new(TaskType::SendEmail {
            to: "test@example.com".to_string(),
            subject: "Test".to_string(),
            text_body: Some("Text".to_string()),
            html_body: Some("<p>HTML</p>".to_string()),
        }))
        .await
        .unwrap_err();
    assert!(mail_err.to_string().contains("Mailer not configured"));
}

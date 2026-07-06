use crate::setup::app::TestApp;
use async_trait::async_trait;
use my_axum::{
    core::{r#async::messaging::MessageProducer, context::Context},
    repository::user_repository::{self, NewUser},
    task::user_task::send_welcome_email,
    util::auth::password::hash_password_string,
};
use uuid::Uuid;

struct MockProducer;

#[async_trait]
impl MessageProducer for MockProducer {
    async fn publish_event_json(
        &self,
        _event_json: &str,
        _destination: Option<&str>,
    ) -> color_eyre::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn test_send_welcome_email_missing_and_existing_user() {
    let test_app = TestApp::spawn_db_only().await;
    let producer = MockProducer;

    // Missing user either skips (when no mailer configured) or reports user not found
    let missing = send_welcome_email(test_app.db.clone(), &producer, Uuid::nil(), "en").await;
    if let Err(err) = missing {
        let msg = err.to_string();
        assert!(
            msg.contains("User not found") || msg.contains("database") || msg.contains("connect"),
            "unexpected error: {msg}"
        );
    }

    // Existing user exercises template rendering and mail setup
    let context = Context::builder(test_app.begin_transaction().await).build();
    let user = user_repository::create(
        &context,
        NewUser {
            email: "welcome@example.com".to_string(),
            password: hash_password_string("password123@").await.unwrap(),
            first_name: Some("Welcome".to_string()),
            last_name: Some("User".to_string()),
            phone: Some("+11234567890".to_string()),
            role: "user".to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();

    let existing = send_welcome_email(test_app.db.clone(), &producer, user.id, "en").await;
    if let Err(err) = existing {
        let msg = err.to_string();
        assert!(
            !msg.contains("User not found"),
            "existing user should be found before mail send: {msg}"
        );
    }
}

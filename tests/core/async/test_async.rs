use async_trait::async_trait;
use color_eyre::eyre;
use my_axum::core::r#async::{
    TaskEvent, TaskPriority, TaskType, messaging::MessageProducer, publish_task,
    publish_task_with_priority,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone, Default)]
struct MockProducer {
    published: Arc<Mutex<Vec<String>>>,
    fail: Arc<Mutex<bool>>,
}

#[async_trait]
impl MessageProducer for MockProducer {
    async fn publish_event_json(
        &self,
        event_json: &str,
        _destination: Option<&str>,
    ) -> color_eyre::Result<()> {
        if *self.fail.lock().unwrap() {
            return Err(eyre::eyre!("Mock publish failure"));
        }
        self.published.lock().unwrap().push(event_json.to_string());
        Ok(())
    }
}

#[tokio::test]
async fn test_publish_task_priorities_and_error() {
    let producer = MockProducer::default();

    publish_task(&producer, TaskType::CleanupExpiredToken, None)
        .await
        .unwrap();
    publish_task_with_priority(
        &producer,
        TaskType::ProcessUserRegistration {
            user_id: Uuid::from_u128(42),
            locale: "en".to_string(),
        },
        TaskPriority::High,
        Some("priority-topic"),
    )
    .await
    .unwrap();

    let events = producer.published.lock().unwrap().clone();
    let first: TaskEvent = serde_json::from_str(&events[0]).unwrap();
    assert!(matches!(first.task, TaskType::CleanupExpiredToken));
    assert_eq!(first.priority, TaskPriority::Normal);

    let second: TaskEvent = serde_json::from_str(&events[1]).unwrap();
    assert_eq!(second.priority, TaskPriority::High);

    *producer.fail.lock().unwrap() = true;
    let err = publish_task(&producer, TaskType::CleanupExpiredToken, None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Mock publish failure"));
}

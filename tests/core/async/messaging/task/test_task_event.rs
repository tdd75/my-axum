use my_axum::core::r#async::messaging::{TaskEvent, TaskPriority};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct MockTask {
    name: String,
}

#[test]
fn test_task_event_priority_retry_and_serde() {
    assert_eq!(TaskPriority::Low.as_score(), 0);
    assert_eq!(TaskPriority::Normal.as_score(), 1);
    assert_eq!(TaskPriority::High.as_score(), 2);
    assert_eq!(TaskPriority::default(), TaskPriority::Normal);
    assert!(TaskPriority::Low < TaskPriority::Normal && TaskPriority::Normal < TaskPriority::High);

    let mut event = TaskEvent::new(MockTask {
        name: "retry".to_string(),
    });
    assert!(!event.id.is_empty());
    assert_eq!(
        (event.retry_count, event.max_retries, event.priority),
        (0, 3, TaskPriority::Normal)
    );
    assert!(event.should_retry());
    event.increment_retry();
    assert_eq!(event.retry_count, 1);
    event.retry_count = 3;
    assert!(!event.should_retry());

    let high = TaskEvent::with_priority(
        MockTask {
            name: "serialize".to_string(),
        },
        TaskPriority::High,
    );
    assert_eq!(high.priority, TaskPriority::High);
    let json = serde_json::to_string(&high).unwrap();
    let parsed: TaskEvent<MockTask> = serde_json::from_str(&json).unwrap();
    assert_eq!(
        (parsed.id, parsed.created_at, parsed.task.name),
        (high.id, high.created_at, "serialize".to_string())
    );
}

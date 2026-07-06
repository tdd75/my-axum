use axum::extract::ws::Message;
use my_axum::core::broadcast::websocket::{
    BroadcastMessage, broadcast_to_all, broadcast_to_task, broadcast_to_user, clear_registry,
    register_task_websocket, register_user_websocket, unregister_task_websocket,
    unregister_user_websocket,
};
use serde_json::json;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::setup::WEBSOCKET_TEST_LOCK;

#[tokio::test]
async fn test_websocket_registry_broadcast_and_serde() {
    let _guard = WEBSOCKET_TEST_LOCK.lock().await;
    clear_registry().await;

    // BroadcastMessage round-trip
    let msg = BroadcastMessage {
        event_type: "test".to_string(),
        data: json!({"key": "value"}),
    };
    let parsed: BroadcastMessage =
        serde_json::from_str(&serde_json::to_string(&msg).unwrap()).unwrap();
    assert_eq!(
        (parsed.event_type.as_str(), parsed.data["key"].as_str()),
        ("test", Some("value"))
    );

    // Broadcast without listeners is a safe no-op
    broadcast_to_task("missing", msg.clone()).await;

    // Task channel register, direct broadcast, broadcast_to_all, unregister
    let (tx1, mut rx1) = mpsc::unbounded_channel();
    let (tx2, mut rx2) = mpsc::unbounded_channel();
    register_task_websocket("task-a".into(), tx1).await;
    register_task_websocket("task-b".into(), tx2).await;

    broadcast_to_task("task-a", msg.clone()).await;
    assert!(matches!(rx1.recv().await, Some(Message::Text(_))));
    assert!(rx2.try_recv().is_err());

    broadcast_to_all(msg.clone()).await;
    assert!(rx1.try_recv().is_ok());
    assert!(rx2.try_recv().is_ok());

    unregister_task_websocket("task-a".into()).await;
    unregister_task_websocket("task-b".into()).await;
    broadcast_to_task("task-a", msg.clone()).await;
    assert!(rx1.try_recv().is_err());

    // User channel compat helpers
    let user_id = Uuid::now_v7();
    let (utx, mut urx) = mpsc::unbounded_channel();
    register_user_websocket(user_id, utx).await;
    broadcast_to_user(user_id, msg.clone()).await;
    assert!(urx.try_recv().is_ok());
    unregister_user_websocket(user_id).await;
    broadcast_to_user(user_id, msg).await;
    assert!(urx.try_recv().is_err());
}

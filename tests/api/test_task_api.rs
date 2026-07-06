use crate::setup::{WEBSOCKET_TEST_LOCK, app::TestApp, fixture::login_normal_user};
use futures::{SinkExt, StreamExt};
use my_axum::{
    config::setting::Setting,
    core::{
        r#async::{
            messaging::MessageProducer,
            progress::{ProgressReporter, mark_task_queued},
        },
        broadcast::websocket::{BroadcastMessage, broadcast_to_task},
        caching::{cache_task_status, mark_task_alive},
        context::Context,
    },
    repository::user_repository,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

struct NoopProducer;

#[async_trait::async_trait]
impl MessageProducer for NoopProducer {
    async fn publish_event_json(
        &self,
        _json: &str,
        _destination: Option<&str>,
    ) -> color_eyre::Result<()> {
        Ok(())
    }
}

async fn login_user(test_app: &TestApp) -> (String, Uuid) {
    let mut context = Context::builder(test_app.begin_transaction().await).build();
    let (access_token, _) = login_normal_user(&mut context).await;
    let user_id = context.user.as_ref().unwrap().id;
    context.commit().await.unwrap();
    (access_token, user_id)
}

fn task_ws_url(test_app: &TestApp, task_id: &str, access_token: &str) -> String {
    format!(
        "ws://{}/ws/v1/task/{task_id}/?token={access_token}",
        test_app.base_url.replace("http://", "")
    )
}

#[tokio::test]
async fn test_task_progress_websocket_flow() {
    let _guard = WEBSOCKET_TEST_LOCK.lock().await;
    let test_app = TestApp::spawn_app().await;
    let (access_token, _) = login_user(&test_app).await;
    let redis_url = Setting::new().redis_url;

    // 1. Unauthenticated connection rejected
    let unauth_url = format!(
        "ws://{}/ws/v1/task/unauth-{}/",
        test_app.base_url,
        Uuid::new_v4()
    );
    let unauth = connect_async(&unauth_url).await;
    let rejected = match unauth {
        Err(_) => true,
        Ok((ws_stream, _)) => {
            let (_, mut read) = ws_stream.split();
            let msg = tokio::time::timeout(Duration::from_secs(2), read.next()).await;
            msg.is_err() || msg.unwrap().is_none()
        }
    };
    assert!(rejected);

    // 2. Receive live broadcast, handle binary frame, and reconnect cleanly
    let task_id = format!("progress-task-{}", Uuid::new_v4());
    mark_task_queued(&redis_url, &task_id).await;
    let ws_url = task_ws_url(&test_app, &task_id, &access_token);

    let (ws_stream, _) = connect_async(&ws_url).await.unwrap();
    let (mut write, mut read) = ws_stream.split();
    write
        .send(Message::Text(r#"{"action":"ping"}"#.into()))
        .await
        .unwrap();
    write
        .send(Message::Binary(vec![0_u8, 1, 2, 3].into()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;

    broadcast_to_task(
        &task_id,
        BroadcastMessage {
            event_type: "progress".to_string(),
            data: json!({ "task_id": task_id, "percent": 50, "stage": "processing" }),
        },
    )
    .await;
    let frame = tokio::time::timeout(Duration::from_secs(5), read.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let payload: BroadcastMessage = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert_eq!(payload.event_type, "progress");
    assert_eq!(payload.data["percent"], 50);
    write.send(Message::Close(None)).await.ok();
    tokio::time::sleep(Duration::from_millis(150)).await;

    let (second_stream, _) = connect_async(&ws_url).await.unwrap();
    let (mut second_write, mut second_read) = second_stream.split();
    tokio::time::sleep(Duration::from_millis(150)).await;
    broadcast_to_task(
        &task_id,
        BroadcastMessage {
            event_type: "reconnected".to_string(),
            data: json!({ "task_id": task_id, "status": "ready" }),
        },
    )
    .await;
    let frame = tokio::time::timeout(Duration::from_secs(5), second_read.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let payload: BroadcastMessage = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert_eq!(payload.event_type, "reconnected");
    second_write.send(Message::Close(None)).await.ok();

    // 3. When Redis is reachable, a lost task is reported as failed right away
    if mark_task_alive(&redis_url, "redis-probe", 1).await.is_ok() {
        let lost_id = format!("lost-task-{}", Uuid::new_v4());
        let (mut ws_stream, _) = connect_async(&task_ws_url(&test_app, &lost_id, &access_token))
            .await
            .unwrap();
        let message = tokio::time::timeout(Duration::from_secs(5), ws_stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let body: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        assert_eq!(body["data"]["task_id"], lost_id.as_str());
        assert_eq!(body["data"]["status"], "failed");
    }
}

#[tokio::test]
async fn test_task_progress_search_and_cancel_flow() {
    let test_app = TestApp::spawn_app().await;
    let (access_token, user_id) = login_user(&test_app).await;
    let client = reqwest::Client::new();
    let redis_url = Setting::new().redis_url;

    // Verify user exists and seed cached tasks (own completed, other user, dead, alive)
    let own = format!("own-task-{}", Uuid::new_v4());
    let other = format!("other-task-{}", Uuid::new_v4());
    let dead = format!("dead-task-{}", Uuid::new_v4());
    let alive = format!("alive-task-{}", Uuid::new_v4());
    let _ = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        user_repository::find_by_id(&context, user_id)
            .await
            .unwrap()
            .unwrap()
    };

    let mut cached = mark_task_alive(&redis_url, &alive, 30).await.is_ok();
    for (task_id, owner, status) in [
        (&own, user_id, "completed"),
        (&other, Uuid::now_v7(), "completed"),
        (&dead, user_id, "running"),
        (&alive, user_id, "running"),
    ] {
        let msg = BroadcastMessage {
            event_type: "task_progress".to_string(),
            data: json!({
                "task_id": task_id,
                "user_id": owner,
                "percent": 40,
                "status": status,
                "message": "working",
                "result": null
            }),
        };
        cached &= cache_task_status(&redis_url, task_id, &msg).await.is_ok();
    }

    let response = client
        .get(format!(
            "http://{}/api/v1/task/?ids={own},{other},{dead},{alive},missing",
            test_app.base_url
        ))
        .bearer_auth(&access_token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let body: Value = response.json().await.unwrap();
    let items = body["items"].as_array().unwrap();
    if cached {
        let status_of = |id: &str| {
            items
                .iter()
                .find(|item| item["task_id"] == id)
                .map(|item| item["status"].clone())
        };
        assert_eq!(items.len(), 3);
        assert_eq!(status_of(&own), Some(json!("completed")));
        assert_eq!(status_of(&other), None);
        assert_eq!(status_of(&dead), Some(json!("failed")));
        assert_eq!(status_of(&alive), Some(json!("running")));
    } else {
        assert!(items.is_empty());
    }

    // Cancel task marks it cancelled in Redis or returns 503 when Redis is absent
    let cancel_resp = client
        .delete(format!("http://{}/api/v1/task/{alive}/", test_app.base_url))
        .bearer_auth(&access_token)
        .send()
        .await
        .unwrap();
    if cached {
        assert_eq!(cancel_resp.status(), reqwest::StatusCode::NO_CONTENT);
        let producer = NoopProducer;
        let reporter = ProgressReporter::new(&producer, Some(redis_url), alive, user_id);
        assert!(reporter.ensure_running().await.is_err());
    } else {
        assert_eq!(
            cancel_resp.status(),
            reqwest::StatusCode::SERVICE_UNAVAILABLE
        );
    }
}

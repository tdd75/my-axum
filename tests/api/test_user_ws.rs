use crate::setup::{
    app::TestApp,
    fixture::{login_admin_user, login_normal_user},
};
use futures::{SinkExt, StreamExt};
use my_axum::core::context::Context;
use serde_json::Value;
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

async fn send_and_recv(
    write: &mut futures::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        Message,
    >,
    read: &mut futures::stream::SplitStream<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    >,
    text: &str,
) -> Value {
    write.send(Message::Text(text.into())).await.unwrap();
    let msg = tokio::time::timeout(Duration::from_secs(5), read.next())
        .await
        .expect("WebSocket timed out")
        .expect("WebSocket closed")
        .unwrap();
    serde_json::from_str(&msg.into_text().unwrap()).unwrap()
}

#[tokio::test]
async fn test_user_ws_sync_flow() {
    let test_app = TestApp::spawn_app().await;
    let mut context = Context::builder(test_app.begin_transaction().await).build();
    let (user_token, _) = login_normal_user(&mut context).await;
    let user_id = context.user.as_ref().unwrap().id;
    let (admin_token, _) = login_admin_user(&mut context).await;
    context.commit().await.unwrap();

    // Normal user: valid self sync, invalid UUID format, and forbidden other user
    let ws_url = format!("ws://{}/ws/v1/user/?token={user_token}", test_app.base_url);
    let (ws_stream, _) = connect_async(&ws_url).await.unwrap();
    let (mut write, mut read) = ws_stream.split();

    let own = send_and_recv(&mut write, &mut read, &user_id.to_string()).await;
    assert_eq!(own["data"]["email"], "user@example.com");

    let invalid = send_and_recv(&mut write, &mut read, "not-a-uuid").await;
    assert_eq!(invalid["status"], 400);

    let forbidden = send_and_recv(&mut write, &mut read, &Uuid::from_u128(9999).to_string()).await;
    assert_eq!(forbidden["status"], 403);

    write.send(Message::Close(None)).await.ok();

    // Admin: can fetch another user, gets 404 for unknown user
    let admin_ws = format!("ws://{}/ws/v1/user/?token={admin_token}", test_app.base_url);
    let (ws_stream, _) = connect_async(&admin_ws).await.unwrap();
    let (mut write, mut read) = ws_stream.split();

    let other = send_and_recv(&mut write, &mut read, &user_id.to_string()).await;
    assert_eq!(other["data"]["email"], "user@example.com");

    let missing = send_and_recv(&mut write, &mut read, &Uuid::from_u128(9999).to_string()).await;
    assert_eq!(missing["status"], 404);

    write.send(Message::Close(None)).await.ok();
}

#[tokio::test]
async fn test_user_ws_rejects_unauthenticated_connections() {
    let test_app = TestApp::spawn_app().await;

    for suffix in ["", "?token=invalid_token_12345"] {
        let ws_url = format!("ws://{}/ws/v1/user/{suffix}", test_app.base_url);
        let result = connect_async(&ws_url).await;
        let rejected = match result {
            Err(_) => true,
            Ok((ws_stream, _)) => {
                let (_, mut read) = ws_stream.split();
                let msg = tokio::time::timeout(Duration::from_secs(2), read.next()).await;
                msg.is_err() || msg.unwrap().is_none()
            }
        };
        assert!(rejected, "expected WS rejection for suffix `{suffix}`");
    }
}

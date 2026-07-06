use crate::setup::{app::TestApp, fixture::login_normal_user};
use my_axum::{
    core::context::Context,
    repository::user_repository::{self, NewUser},
    service::auth::session_service,
};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

#[tokio::test]
async fn test_upload_presign_validation_and_cancel_flow() {
    let test_app = TestApp::spawn_app().await;
    let client = Client::new();
    let base = test_app.base_url.as_str();

    let (token, unverified_token) = {
        let mut context = Context::builder(test_app.begin_transaction().await).build();
        let (token, _) = login_normal_user(&mut context).await;
        let fresh = user_repository::create(
            &context,
            NewUser {
                email: "fresh@example.com".to_string(),
                role: "user".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
        let (unverified_token, _) = session_service::generate_token_pair(fresh.id, true)
            .await
            .unwrap();
        (token, unverified_token)
    };

    let presign_url = format!("http://{base}/api/v1/upload/presign/");
    let mb = 1024 * 1024_u64;

    // Unverified user rejected
    assert_eq!(
        client
            .post(&presign_url)
            .bearer_auth(&unverified_token)
            .json(&json!({"kind": "file", "content_type": "text/plain", "size": 10, "file_name": "a.txt"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // Valid avatar presign returns PUT URL and headers
    let avatar_resp = client
        .post(&presign_url)
        .bearer_auth(&token)
        .json(&json!({"kind": "avatar", "content_type": "image/webp", "size": 100}))
        .send()
        .await
        .unwrap();
    assert_eq!(avatar_resp.status(), StatusCode::OK);
    let body: Value = avatar_resp.json().await.unwrap();
    let upload_id = body["upload_id"].as_str().unwrap();
    assert!(upload_id.parse::<Uuid>().is_ok());
    assert_eq!(body["method"], "PUT");
    assert!(body["upload_url"].as_str().unwrap().ends_with(".webp"));
    assert_eq!(body["headers"]["content-type"], "image/webp");

    // Cancel frees reserved upload; second delete returns 404
    let cancel_url = format!("http://{base}/api/v1/upload/{upload_id}/");
    assert_eq!(
        client
            .delete(&cancel_url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        client
            .delete(&cancel_url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Disallowed content type rejected; 500 MB allowed, 6 GB rejected with 5 GB limit message
    assert_eq!(
        client
            .post(&presign_url)
            .bearer_auth(&token)
            .json(&json!({"kind": "avatar", "content_type": "text/plain", "size": 100}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .post(&presign_url)
            .bearer_auth(&token)
            .json(&json!({"kind": "file", "content_type": "video/mp4", "size": 500 * mb, "file_name": "a.mp4"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let too_large = client
        .post(&presign_url)
        .bearer_auth(&token)
        .json(&json!({"kind": "file", "content_type": "video/mp4", "size": 6 * 1024 * mb, "file_name": "a.mp4"}))
        .send()
        .await
        .unwrap();
    assert_eq!(too_large.status(), StatusCode::BAD_REQUEST);
    assert!(
        too_large.json::<Value>().await.unwrap()["message"]
            .as_str()
            .unwrap()
            .contains("5 GB")
    );
}

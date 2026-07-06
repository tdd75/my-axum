use crate::setup::app::TestApp;

#[tokio::test]
async fn serves_swagger_ui_with_local_assets_and_openapi_schema() {
    let app = TestApp::spawn_app().await;
    let docs = format!("http://{}/docs/", app.base_url);
    let client = reqwest::Client::new();
    let page = client
        .get(&docs)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    for asset in ["swagger-ui-bundle.js", "swagger-ui.css"] {
        assert!(page.contains(asset));
        let response = client
            .get(format!("{docs}{asset}"))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert!(!response.bytes().await.unwrap().is_empty());
    }
    let schema: serde_json::Value = client
        .get(format!("{docs}openapi.json"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(schema["paths"].is_object());
}

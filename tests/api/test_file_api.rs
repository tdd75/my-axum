use my_axum::{
    core::context::Context,
    repository::{
        folder_repository,
        upload_repository::{self, NewUpload, UploadChangeset},
        user_repository,
    },
};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::setup::{app::TestApp, fixture::login_normal_user};

async fn setup() -> (TestApp, String) {
    let test_app = TestApp::spawn_app().await;
    let mut context = Context::builder(test_app.begin_transaction().await).build();
    let (access_token, _) = login_normal_user(&mut context).await;
    context.commit().await.unwrap();
    (test_app, access_token)
}

fn url(test_app: &TestApp, path: &str) -> String {
    format!("http://{}/api/v1{path}", test_app.base_url)
}

async fn insert_files(test_app: &TestApp, files: &[(&str, i64)]) -> Vec<Uuid> {
    let context = Context::builder(test_app.begin_transaction().await).build();
    let user = user_repository::find_by_email(&context, "user@example.com")
        .await
        .unwrap()
        .unwrap();
    let mut ids = Vec::new();
    for (name, size) in files {
        let upload = upload_repository::create(
            &context,
            NewUpload {
                user_id: user.id,
                kind: "file".to_string(),
                object_key: format!("file/{name}"),
                name: Some(name.to_string()),
                content_type: match name.rsplit('.').next() {
                    Some("mp3") => "audio/mpeg",
                    Some("mp4") => "video/mp4",
                    Some("png") => "image/png",
                    Some("pdf") => "application/pdf",
                    _ => "text/plain",
                }
                .to_string(),
                size: *size,
                status: "attached".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        ids.push(upload.id);
    }
    context.commit().await.unwrap();
    ids
}

async fn names(client: &Client, test_app: &TestApp, token: &str, query: &str) -> Vec<String> {
    let list: Value = client
        .get(url(test_app, &format!("/file/{query}")))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_string())
        .collect()
}

async fn upload_named(client: &Client, test_app: &TestApp, token: &str, body: Value) -> Value {
    let storage = test_app.storage.clone().unwrap();
    let presigned: Value = client
        .post(url(test_app, "/upload/presign/"))
        .bearer_auth(token)
        .json(
            &json!({"kind": "file", "content_type": "text/plain", "size": 2, "file_name": "a.txt"}),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let key = storage
        .key_of(presigned["upload_url"].as_str().unwrap())
        .unwrap();
    storage
        .write(&key, b"hi".to_vec(), "text/plain")
        .await
        .unwrap();
    let mut body = body;
    body["upload_id"] = presigned["upload_id"].clone();
    let response = client
        .post(url(test_app, "/file/"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    response.json().await.unwrap()
}

#[tokio::test]
async fn test_file_upload_list_download_delete_and_quota() {
    let (test_app, token) = setup().await;
    let client = Client::new();
    let storage = test_app.storage.clone().unwrap();

    // Presign, write to storage, attach, list, download, delete
    let presigned: Value = client
        .post(url(&test_app, "/upload/presign/"))
        .bearer_auth(&token)
        .json(&json!({"kind": "file", "content_type": "text/plain", "size": 5, "file_name": "báo cáo.txt"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let key = storage
        .key_of(presigned["upload_url"].as_str().unwrap())
        .unwrap();
    assert!(key.ends_with(".txt"));
    storage
        .write(&key, b"hello".to_vec(), "text/plain")
        .await
        .unwrap();

    let created = client
        .post(url(&test_app, "/file/"))
        .bearer_auth(&token)
        .json(&json!({"upload_id": presigned["upload_id"]}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), StatusCode::CREATED);
    let file: Value = created.json().await.unwrap();
    assert_eq!(file["name"], "báo cáo.txt");
    let file_url = url(
        &test_app,
        &format!("/file/{}/", file["id"].as_str().unwrap()),
    );

    let list: Value = client
        .get(url(&test_app, "/file/"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["count"], 1);
    assert!(
        list["items"][0]["preview_url"]
            .as_str()
            .unwrap()
            .ends_with(&key)
    );

    let detail: Value = client
        .get(&file_url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(detail["download_url"].as_str().unwrap().ends_with(&key));

    assert_eq!(
        client
            .delete(&file_url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert!(storage.stat(&key).await.unwrap().is_none());
    assert_eq!(
        client
            .get(&file_url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Quota enforcement on presign and usage reporting in list
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user = user_repository::find_by_email(&context, "user@example.com")
            .await
            .unwrap()
            .unwrap();
        upload_repository::create(
            &context,
            NewUpload {
                user_id: user.id,
                kind: "file".to_string(),
                object_key: "file/big.bin".to_string(),
                content_type: "application/octet-stream".to_string(),
                size: 2 * 1024 * 1024 * 1024 - 10,
                status: "attached".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }
    assert_eq!(
        client
            .post(url(&test_app, "/upload/presign/"))
            .bearer_auth(&token)
            .json(&json!({"kind": "file", "content_type": "text/plain", "size": 11, "file_name": "a.txt"}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    let list: Value = client
        .get(url(&test_app, "/file/"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["used_bytes"], 2u64 * 1024 * 1024 * 1024 - 10);
    assert_eq!(list["quota_bytes"], 2u64 * 1024 * 1024 * 1024);
}

#[tokio::test]
async fn test_file_export_queue_and_cancel_flow() {
    let (test_app, token) = setup().await;
    let client = Client::new();
    let storage = test_app.storage.clone().unwrap();

    // Without producer export returns 503
    assert_eq!(
        client
            .post(url(&test_app, "/file/export/"))
            .bearer_auth(&token)
            .json(&json!({"ids": [Uuid::now_v7()]}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::SERVICE_UNAVAILABLE
    );

    // Full export queue returns 429; cancel handles exporting, pending (with zip), and unknown
    let user_id = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user = user_repository::find_by_email(&context, "user@example.com")
            .await
            .unwrap()
            .unwrap();
        for index in 0..5 {
            upload_repository::create(
                &context,
                NewUpload {
                    user_id: user.id,
                    kind: "export".to_string(),
                    object_key: format!("export/{}/task-{index}.zip", user.id),
                    content_type: "application/zip".to_string(),
                    status: "exporting".to_string(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
        context.commit().await.unwrap();
        user.id
    };

    assert_eq!(
        client
            .post(url(&test_app, "/file/export/"))
            .bearer_auth(&token)
            .json(&json!({"ids": [Uuid::now_v7()]}))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::TOO_MANY_REQUESTS
    );

    let key0 = format!("export/{user_id}/task-0.zip");
    assert_eq!(
        client
            .delete(url(&test_app, "/file/export/task-0/"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        assert_eq!(
            upload_repository::find_by_object_key(&context, &key0)
                .await
                .unwrap()
                .unwrap()
                .status,
            "cancelled"
        );
    }

    let zip_key = format!("export/{user_id}/task-pending.zip");
    storage
        .write(&zip_key, b"zip".to_vec(), "application/zip")
        .await
        .unwrap();
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        upload_repository::create(
            &context,
            NewUpload {
                user_id,
                kind: "export".to_string(),
                object_key: zip_key.clone(),
                content_type: "application/zip".to_string(),
                status: "pending".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }
    assert_eq!(
        client
            .delete(url(&test_app, "/file/export/task-pending/"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert!(storage.read(&zip_key).await.is_err());
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        assert!(
            upload_repository::find_by_object_key(&context, &zip_key)
                .await
                .unwrap()
                .is_none()
        );
    }

    assert_eq!(
        client
            .delete(url(&test_app, "/file/export/unknown/"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn test_file_search_filters_ordering_and_storyboard() {
    let (test_app, token) = setup().await;
    let client = Client::new();

    // Order by default, size, name
    insert_files(&test_app, &[("a.txt", 30), ("b.txt", 10), ("c.txt", 20)]).await;
    assert_eq!(
        names(&client, &test_app, &token, "").await,
        ["c.txt", "b.txt", "a.txt"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?order_by=size").await,
        ["b.txt", "c.txt", "a.txt"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?order_by=name").await,
        ["a.txt", "b.txt", "c.txt"]
    );

    // Search by name (case-insensitive, literal `_`, NFC/NFD accents), extension, media, storyboard
    let (test_app, token) = setup().await;
    let ids = insert_files(
        &test_app,
        &[
            ("Report_1.PDF", 1),
            ("report-1.txt", 1),
            ("photo.png", 1),
            ("song.mp3", 1),
            ("clip.mp4", 1),
            ("Người thương.mp3", 1),
            ("pdf", 1),
        ],
    )
    .await;
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        upload_repository::update(
            &context,
            ids[4],
            UploadChangeset {
                storyboard_key: Some(Some("storyboard/file/clip.mp4.jpg".to_string())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }

    assert_eq!(
        names(&client, &test_app, &token, "?name=REPORT").await,
        ["report-1.txt", "Report_1.PDF"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?name=t_1").await,
        ["Report_1.PDF"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?name=thương").await,
        ["Người thương.mp3"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?ext=pdf").await,
        ["Report_1.PDF"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?ext=pdf,txt").await,
        ["report-1.txt", "Report_1.PDF"]
    );
    let all_list: Value = client
        .get(url(&test_app, "/file/"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        all_list["extensions"],
        json!(["mp3", "mp4", "pdf", "png", "txt"])
    );

    assert_eq!(
        names(&client, &test_app, &token, "?media=audio").await,
        ["Người thương.mp3", "song.mp3"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?media=image").await,
        ["photo.png"]
    );
    let mut docs = names(&client, &test_app, &token, "?media=document").await;
    docs.sort();
    assert_eq!(docs, ["Report_1.PDF", "pdf", "report-1.txt"]);

    let videos: Value = client
        .get(url(&test_app, "/file/?media=video"))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(videos["items"][0]["name"], "clip.mp4");
    assert!(
        videos["items"][0]["storyboard_url"]
            .as_str()
            .unwrap()
            .ends_with("storyboard/file/clip.mp4.jpg")
    );
}

#[tokio::test]
async fn test_file_share_and_name_conflicts_flow() {
    let (test_app, token) = setup().await;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();

    // Share link create (idempotent), public redirect, revoke
    let id = insert_files(&test_app, &[("shared.txt", 5)]).await[0];
    let share_url = url(&test_app, &format!("/file/{id}/share/"));
    let first_share: Value = client
        .post(&share_url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let share_token = first_share["share_token"].as_str().unwrap().to_string();
    let second_share: Value = client
        .post(&share_url)
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(second_share["share_token"], share_token);

    let public_url = url(&test_app, &format!("/share/{share_token}/"));
    let redirect = client.get(&public_url).send().await.unwrap();
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    assert!(
        redirect.headers()["location"]
            .to_str()
            .unwrap()
            .ends_with("file/shared.txt")
    );
    assert_eq!(
        client
            .delete(&share_url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        client.get(&public_url).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );

    // Name conflicts: detect, keep_both, replace
    let first = upload_named(&client, &test_app, &token, json!({})).await;
    let conflicts: Value = client
        .post(url(&test_app, "/file/conflicts/"))
        .bearer_auth(&token)
        .json(&json!({"names": ["a.txt", "b.txt"]}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conflicts["names"], json!(["a.txt"]));

    let kept = upload_named(
        &client,
        &test_app,
        &token,
        json!({"on_conflict": "keep_both"}),
    )
    .await;
    assert_eq!(kept["name"], "a (1).txt");

    let replaced = upload_named(
        &client,
        &test_app,
        &token,
        json!({"on_conflict": "replace"}),
    )
    .await;
    assert_eq!(replaced["name"], "a.txt");
    assert_eq!(
        client
            .get(url(
                &test_app,
                &format!("/file/{}/", first["id"].as_str().unwrap()),
            ))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn test_file_grouped_search_flow() {
    let (test_app, token) = setup().await;
    let client = Client::new();

    // Folder tree grouping, pagination, and path search
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user = user_repository::find_by_email(&context, "user@example.com")
            .await
            .unwrap()
            .unwrap();
        let folder = async |name: &str, parent_id: Option<Uuid>| {
            folder_repository::create(
                &context,
                folder_repository::NewFolder {
                    user_id: user.id,
                    parent_id,
                    name: name.to_string(),
                },
            )
            .await
            .unwrap()
            .id
        };
        let a = folder("A", None).await;
        let x = folder("x", Some(a)).await;
        let ab = folder("AB", None).await;
        let b = folder("B", None).await;
        for (folder_id, name) in [
            (None, "top.txt"),
            (Some(b), "b.txt"),
            (Some(a), "a10.txt"),
            (Some(ab), "ab.txt"),
            (Some(x), "x.pdf"),
            (Some(a), "a2.txt"),
        ] {
            upload_repository::create(
                &context,
                NewUpload {
                    user_id: user.id,
                    kind: "file".to_string(),
                    object_key: format!("file/{name}"),
                    folder_id,
                    name: Some(name.to_string()),
                    content_type: "text/plain".to_string(),
                    size: 1,
                    status: "attached".to_string(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
        context.commit().await.unwrap();
    }

    assert_eq!(
        names(
            &client,
            &test_app,
            &token,
            "?media=document&group_by=folder&page_size=50"
        )
        .await,
        ["top.txt", "a2.txt", "a10.txt", "x.pdf", "ab.txt", "b.txt"]
    );
    assert_eq!(
        names(
            &client,
            &test_app,
            &token,
            "?media=document&group_by=folder&page=2&page_size=2"
        )
        .await,
        ["a10.txt", "x.pdf"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?group_by=folder&name=a/x").await,
        ["x.pdf"]
    );
    assert_eq!(
        names(
            &client,
            &test_app,
            &token,
            "?group_by=folder&name=A%20/%20x%20/%20x.p"
        )
        .await,
        ["x.pdf"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?group_by=folder&name=ab").await,
        ["ab.txt"]
    );
    assert!(
        names(&client, &test_app, &token, "?name=a/x")
            .await
            .is_empty()
    );

    // Type, size, and date grouping
    let (test_app, token) = setup().await;
    insert_files(
        &test_app,
        &[
            ("z.pdf", 2 << 20),
            ("readme", 10),
            ("a.txt", 10),
            ("b.PDF", 20 << 10),
            ("c10.txt", 10),
            ("c9.txt", 10),
        ],
    )
    .await;
    assert_eq!(
        names(&client, &test_app, &token, "?group_by=type").await,
        ["b.PDF", "z.pdf", "a.txt", "c9.txt", "c10.txt", "readme"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?group_by=size").await,
        ["z.pdf", "b.PDF", "a.txt", "c9.txt", "c10.txt", "readme"]
    );
    assert_eq!(
        names(&client, &test_app, &token, "?group_by=date&utc_offset=420").await,
        ["a.txt", "b.PDF", "c9.txt", "c10.txt", "readme", "z.pdf"]
    );
}

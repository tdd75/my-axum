use crate::setup::{
    app::TestApp,
    fixture::{login_admin_user, login_normal_user, sign_up},
};
use my_axum::{
    core::context::Context,
    dto::user_dto::UserCreateDTO,
    repository::{
        auth::{email_verify_code_repository, password_reset_repository},
        upload_repository::{self, NewUpload},
        user_repository,
    },
    use_case::user::create_user_use_case,
};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

async fn setup_admin() -> (TestApp, String, Uuid) {
    let test_app = TestApp::spawn_app().await;
    let mut context = Context::builder(test_app.begin_transaction().await).build();
    let (token, _) = login_admin_user(&mut context).await;
    let admin_id = context.user.as_ref().unwrap().id;
    context.commit().await.unwrap();
    (test_app, token, admin_id)
}

fn user_url(test_app: &TestApp, path: &str) -> String {
    format!("http://{}/api/v1/user/{path}", test_app.base_url)
}

async fn login_status(test_app: &TestApp, email: &str, password: &str) -> StatusCode {
    Client::new()
        .post(format!("http://{}/api/v1/auth/login/", test_app.base_url))
        .json(&json!({ "email": email, "password": password }))
        .send()
        .await
        .unwrap()
        .status()
}

async fn refresh_status(test_app: &TestApp, refresh: &str) -> StatusCode {
    Client::new()
        .post(format!(
            "http://{}/api/v1/auth/refresh-token/",
            test_app.base_url
        ))
        .json(&json!({ "refresh_token": refresh }))
        .send()
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn test_user_crud_and_validation_flow() {
    let (test_app, token, _) = setup_admin().await;
    let storage = test_app.storage.clone().unwrap();
    let client = Client::new();

    // Create with role and phone + validation errors (bad phone, bad role, duplicate email)
    let created: Value = client
        .post(user_url(&test_app, ""))
        .bearer_auth(&token)
        .json(&json!({
            "email": "john.doe@example.com",
            "password": "password",
            "first_name": "John",
            "last_name": "Doe",
            "phone": "+84912345678",
            "role": "admin"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let user_id = created["id"].as_str().unwrap().parse::<Uuid>().unwrap();
    assert_eq!(created["email"], "john.doe@example.com");
    assert_eq!(created["role"], "admin");
    assert_eq!(created["phone"], "+84912345678");
    assert!(created.get("password").is_none());

    for (body, expected) in [
        (
            json!({ "email": "bad@example.com", "password": "password", "phone": "0912345678" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "email": "badrole@example.com", "password": "password", "role": "superhero" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "email": "john.doe@example.com", "password": "password" }),
            StatusCode::CONFLICT,
        ),
    ] {
        let resp = client
            .post(user_url(&test_app, ""))
            .bearer_auth(&token)
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected);
    }

    // Read existing + 404 missing
    let fetched: Value = client
        .get(user_url(&test_app, &format!("{user_id}/")))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fetched["email"], "john.doe@example.com");
    assert_eq!(
        client
            .get(user_url(&test_app, &format!("{}/", Uuid::from_u128(9999))))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Update invalidates pending verification & reset codes, rejects duplicate email & 404
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        assert!(
            email_verify_code_repository::find_by_user_id(&context, user_id)
                .await
                .unwrap()
                .is_some()
        );
        password_reset_repository::create(
            &context,
            password_reset_repository::NewPasswordResetToken {
                user_id,
                token: "123456".into(),
                expires_at: "2099-01-01T00:00:00Z".parse().unwrap(),
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }

    let updated: Value = client
        .patch(user_url(&test_app, &format!("{user_id}/")))
        .bearer_auth(&token)
        .json(&json!({
            "email": "updated@example.com",
            "first_name": "Updated",
            "last_name": "Name"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated["email"], "updated@example.com");
    assert_eq!(updated["first_name"], "Updated");
    assert_eq!(updated["last_name"], "Name");

    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        assert!(
            email_verify_code_repository::find_by_user_id(&context, user_id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            password_reset_repository::find_by_user_id(&context, user_id)
                .await
                .unwrap()
                .is_none()
        );
    }

    // Duplicate email on update returns 409; missing user returns 404
    assert_eq!(
        client
            .patch(user_url(&test_app, &format!("{user_id}/")))
            .bearer_auth(&token)
            .json(&json!({ "email": "admin@example.com" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        client
            .patch(user_url(&test_app, &format!("{}/", Uuid::from_u128(9999))))
            .bearer_auth(&token)
            .json(&json!({ "first_name": "Missing" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Delete removes user, DB uploads, and storage objects
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        upload_repository::create(
            &context,
            NewUpload {
                user_id,
                kind: "file".to_string(),
                object_key: "file/gone.txt".to_string(),
                content_type: "text/plain".to_string(),
                size: 5,
                status: "attached".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }
    storage
        .write("file/gone.txt", b"hello".to_vec(), "text/plain")
        .await
        .unwrap();

    let deleted = client
        .delete(user_url(&test_app, &format!("{user_id}/")))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    let context = Context::builder(test_app.begin_transaction().await).build();
    assert!(
        user_repository::find_by_id(&context, user_id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        upload_repository::find_by_user(&context, user_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(storage.stat("file/gone.txt").await.unwrap().is_none());
}

#[tokio::test]
async fn test_user_search_filters_ordering_usage_and_limits() {
    let (test_app, admin_token, _) = setup_admin().await;
    let client = Client::new();

    // Seed normal user + 3 searchable users + uploads for storage usage
    let (normal_token, alice_id) = {
        let mut context = Context::builder(test_app.begin_transaction().await).build();
        let (normal_token, _) = login_normal_user(&mut context).await;
        let mut alice_id = Uuid::nil();
        for (email, first, last, role) in [
            ("order_alice@example.com", "Alice", "Smith", Some("admin")),
            ("order_bob@example.com", "Bob", "Johnson", None),
            ("order_charlie@example.com", "Charlie", "Brown", None),
        ] {
            let created = create_user_use_case::execute(
                &context,
                UserCreateDTO {
                    email: email.to_string(),
                    password: "password123@".to_string(),
                    first_name: Some(first.to_string()),
                    last_name: Some(last.to_string()),
                    phone: None,
                    role: role.map(str::to_string),
                },
            )
            .await
            .unwrap()
            .data;
            if first == "Alice" {
                alice_id = created.id;
            }
        }
        for (key, size, status, share) in [
            ("file/a.txt", 5, "attached", Some("tok".to_string())),
            ("file/b.txt", 3, "pending", None),
        ] {
            upload_repository::create(
                &context,
                NewUpload {
                    user_id: alice_id,
                    kind: "file".to_string(),
                    object_key: key.to_string(),
                    content_type: "text/plain".to_string(),
                    size,
                    status: status.to_string(),
                    share_token: share,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
        context.commit().await.unwrap();
        (normal_token, alice_id)
    };

    // Normal user forbidden
    assert_eq!(
        client
            .get(user_url(&test_app, ""))
            .bearer_auth(&normal_token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );

    // No filters returns all 5 users
    let all: Value = client
        .get(user_url(&test_app, ""))
        .bearer_auth(&admin_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(all["count"], 5);

    // Filter by email, role, first_name, last_name + verify storage usage
    let filtered: Value = client
        .get(user_url(
            &test_app,
            "?email=order_alice&role=admin&first_name=Alice&last_name=Smith",
        ))
        .bearer_auth(&admin_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(filtered["count"], 1);
    assert_eq!(filtered["items"][0]["id"], alice_id.to_string());
    assert_eq!(filtered["items"][0]["storage"]["file_count"], 1);
    assert_eq!(filtered["items"][0]["storage"]["used_bytes"], 8);
    assert_eq!(filtered["items"][0]["storage"]["shared_count"], 1);

    // Ordering across supported fields
    let asc: Value = client
        .get(user_url(&test_app, "?email=order_&order_by=+first_name"))
        .bearer_auth(&admin_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let names_asc: Vec<&str> = asc["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["first_name"].as_str().unwrap())
        .collect();
    assert_eq!(names_asc, vec!["Alice", "Bob", "Charlie"]);

    let desc: Value = client
        .get(user_url(&test_app, "?email=order_&order_by=-first_name"))
        .bearer_auth(&admin_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let names_desc: Vec<&str> = desc["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["first_name"].as_str().unwrap())
        .collect();
    assert_eq!(names_desc, vec!["Charlie", "Bob", "Alice"]);

    for order_by in ["+email", "-last_name", "+created_at", "-updated_at"] {
        let resp = client
            .get(user_url(
                &test_app,
                &format!("?email=order_&order_by={order_by}"),
            ))
            .bearer_auth(&admin_token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // Page-size limit applies both with explicit query and without query
    let limited_app = TestApp::spawn_app_with_page_size_limit(2).await;
    let limited_token = {
        let mut context = Context::builder(limited_app.begin_transaction().await).build();
        let (token, _) = login_admin_user(&mut context).await;
        for i in 1..=4 {
            create_user_use_case::execute(
                &context,
                UserCreateDTO {
                    email: format!("limit_{i}@example.com"),
                    password: "password123@".to_string(),
                    first_name: Some(format!("L{i}")),
                    last_name: None,
                    phone: None,
                    role: None,
                },
            )
            .await
            .unwrap();
        }
        context.commit().await.unwrap();
        token
    };
    for query in ["?email=limit_&page_size=10&order_by=+id", ""] {
        let body: Value = client
            .get(user_url(&limited_app, query))
            .bearer_auth(&limited_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(body["items"].as_array().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn test_admin_management_actions_flow() {
    let (test_app, token, admin_id) = setup_admin().await;
    let client = Client::new();

    // Admin cannot delete, demote, or lock self; unknown user returns 404
    assert_eq!(
        client
            .delete(user_url(&test_app, &format!("{admin_id}/")))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .put(user_url(&test_app, &format!("{admin_id}/role/")))
            .bearer_auth(&token)
            .json(&json!({ "role": "user" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .put(user_url(&test_app, &format!("{admin_id}/status/")))
            .bearer_auth(&token)
            .json(&json!({ "active": false }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .put(user_url(
                &test_app,
                &format!("{}/role/", Uuid::from_u128(9999))
            ))
            .bearer_auth(&token)
            .json(&json!({ "role": "user" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    // Sign up a member
    let tokens: Value = sign_up(
        &test_app,
        &json!({ "email": "member@example.com", "password": "password123@", "first_name": "Mem" }),
    )
    .await
    .json()
    .await
    .unwrap();
    let access = tokens["access"].as_str().unwrap().to_string();
    let refresh = tokens["refresh"].as_str().unwrap().to_string();
    let profile: Value = client
        .get(format!("http://{}/api/v1/user/profile/", test_app.base_url))
        .bearer_auth(&access)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = profile["id"].as_str().unwrap().parse::<Uuid>().unwrap();

    // Lock revokes sessions & blocks auth; unlock restores login
    let locked: Value = client
        .put(user_url(&test_app, &format!("{id}/status/")))
        .bearer_auth(&token)
        .json(&json!({ "active": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(locked["active"], false);
    assert_eq!(locked["security"]["session_count"], 0);
    assert_eq!(
        client
            .get(format!("http://{}/api/v1/user/profile/", test_app.base_url))
            .bearer_auth(&access)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        refresh_status(&test_app, &refresh).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login_status(&test_app, "member@example.com", "password123@").await,
        StatusCode::FORBIDDEN
    );
    client
        .put(user_url(&test_app, &format!("{id}/status/")))
        .bearer_auth(&token)
        .json(&json!({ "active": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(
        login_status(&test_app, "member@example.com", "password123@").await,
        StatusCode::OK
    );

    // Admin sets password (weak rejected, valid revokes sessions) and revokes sessions
    assert_eq!(
        client
            .put(user_url(&test_app, &format!("{id}/password/")))
            .bearer_auth(&token)
            .json(&json!({ "password": "123" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .put(user_url(&test_app, &format!("{id}/password/")))
            .bearer_auth(&token)
            .json(&json!({ "password": "NewP@ssw0rd1" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        login_status(&test_app, "member@example.com", "NewP@ssw0rd1").await,
        StatusCode::OK
    );

    assert_eq!(
        client
            .delete(user_url(&test_app, &format!("{id}/sessions/")))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    let detail: Value = client
        .get(user_url(&test_app, &format!("{id}/")))
        .bearer_auth(&token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["security"]["session_count"], 0);
    assert_eq!(detail["has_password"], true);

    // Log in again after session revocation so quota check uses a live token
    let fresh_access = client
        .post(format!("http://{}/api/v1/auth/login/", test_app.base_url))
        .json(&json!({ "email": "member@example.com", "password": "NewP@ssw0rd1" }))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap()["access"]
        .as_str()
        .unwrap()
        .to_string();

    // Role, email verification, and storage quota (enforced on upload presign, reset via null)
    let promoted: Value = client
        .put(user_url(&test_app, &format!("{id}/role/")))
        .bearer_auth(&token)
        .json(&json!({ "role": "admin" }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(promoted["role"], "admin");

    let unverified: Value = client
        .put(user_url(&test_app, &format!("{id}/email-verification/")))
        .bearer_auth(&token)
        .json(&json!({ "verified": false }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(unverified["email_verified"], false);
    client
        .put(user_url(&test_app, &format!("{id}/email-verification/")))
        .bearer_auth(&token)
        .json(&json!({ "verified": true }))
        .send()
        .await
        .unwrap();

    let capped: Value = client
        .put(user_url(&test_app, &format!("{id}/quota/")))
        .bearer_auth(&token)
        .json(&json!({ "quota_bytes": 1024 }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(capped["storage_quota_bytes"], 1024);
    assert_eq!(capped["storage"]["quota_bytes"], 1024);
    assert_eq!(
        client
            .post(format!(
                "http://{}/api/v1/upload/presign/",
                test_app.base_url
            ))
            .bearer_auth(&fresh_access)
            .json(&json!({
                "kind": "file",
                "content_type": "text/plain",
                "size": 2048,
                "file_name": "a.txt"
            }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    let default_quota: Value = client
        .put(user_url(&test_app, &format!("{id}/quota/")))
        .bearer_auth(&token)
        .json(&json!({ "quota_bytes": null }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(default_quota["storage_quota_bytes"].is_null());
    assert_eq!(
        default_quota["storage"]["quota_bytes"],
        2_u64 * 1024 * 1024 * 1024
    );
}

#[tokio::test]
async fn test_profile_avatar_and_delete_own_account_flow() {
    let test_app = TestApp::spawn_app().await;
    let storage = test_app.storage.clone().unwrap();
    let client = Client::new();
    let mut context = Context::builder(test_app.begin_transaction().await).build();
    let (token, _) = login_normal_user(&mut context).await;
    context.commit().await.unwrap();

    let profile_url = format!("http://{}/api/v1/user/profile/", test_app.base_url);
    let upload_avatar = || async {
        let presigned: Value = client
            .post(format!(
                "http://{}/api/v1/upload/presign/",
                test_app.base_url
            ))
            .bearer_auth(&token)
            .json(&json!({ "kind": "avatar", "content_type": "image/png", "size": 10 }))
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
            .operator()
            .write_with(&key, b"fake-image".to_vec())
            .content_type("image/png")
            .await
            .unwrap();
        presigned["upload_id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap()
    };

    // Set, reject reuse, replace (deletes previous), and remove avatar
    let first_id = upload_avatar().await;
    let first_resp: Value = client
        .patch(&profile_url)
        .bearer_auth(&token)
        .json(&json!({ "avatar_upload_id": first_id }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let first_key = storage
        .key_of(first_resp["avatar"].as_str().unwrap())
        .unwrap();
    assert!(first_key.starts_with("avatar/") && first_key.ends_with(".png"));

    assert_eq!(
        client
            .patch(&profile_url)
            .bearer_auth(&token)
            .json(&json!({ "avatar_upload_id": first_id }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );

    let second_id = upload_avatar().await;
    let second_resp: Value = client
        .patch(&profile_url)
        .bearer_auth(&token)
        .json(&json!({ "avatar_upload_id": second_id }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let second_key = storage
        .key_of(second_resp["avatar"].as_str().unwrap())
        .unwrap();
    assert!(!storage.operator().exists(&first_key).await.unwrap());

    let removed: Value = client
        .patch(&profile_url)
        .bearer_auth(&token)
        .json(&json!({ "avatar_upload_id": null }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(removed["avatar"].is_null());
    assert!(!storage.operator().exists(&second_key).await.unwrap());

    // Delete own account requires matching password and clears cookies
    assert_eq!(
        client
            .delete(&profile_url)
            .bearer_auth(&token)
            .json(&json!({ "confirmation": "nope" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    let deleted = client
        .delete(&profile_url)
        .bearer_auth(&token)
        .json(&json!({ "confirmation": "user_password" }))
        .send()
        .await
        .unwrap();
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    assert!(
        deleted
            .headers()
            .get_all("set-cookie")
            .iter()
            .any(|c| c.to_str().unwrap().starts_with("refresh_token=;"))
    );
    assert_eq!(
        client
            .get(&profile_url)
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

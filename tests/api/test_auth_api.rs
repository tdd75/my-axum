use async_trait::async_trait;
use axum::http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use my_axum::{
    config::setting::Setting,
    core::{r#async::messaging::MessageProducer, context::Context},
    dto::user_dto::UserCreateDTO,
    repository::{
        auth::{email_verify_code_repository, password_reset_repository},
        user_repository::{self, NewUser},
    },
    service::auth::session_service,
};
use reqwest::{Client, redirect::Policy};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::setup::{app::TestApp, fixture};

#[derive(Clone, Default)]
struct RecordingProducer {
    events: Arc<Mutex<Vec<String>>>,
    fail: bool,
}

impl RecordingProducer {
    fn ok() -> (Self, Arc<Mutex<Vec<String>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                events: events.clone(),
                fail: false,
            },
            events,
        )
    }

    fn failing() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
            fail: true,
        }
    }
}

#[async_trait]
impl MessageProducer for RecordingProducer {
    async fn publish_event_json(
        &self,
        event_json: &str,
        _destination: Option<&str>,
    ) -> color_eyre::Result<()> {
        if self.fail {
            return Err(color_eyre::eyre::eyre!("simulated publish failure"));
        }
        self.events.lock().unwrap().push(event_json.to_string());
        Ok(())
    }
}

fn cookies_of(response: &reqwest::Response) -> Vec<String> {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|h| h.to_str().unwrap().to_string())
        .collect()
}

async fn stored_verify_code(test_app: &TestApp, user_id: Uuid) -> Option<(String, i32)> {
    let context = Context::builder(test_app.begin_transaction().await).build();
    email_verify_code_repository::find_by_user_id(&context, user_id)
        .await
        .unwrap()
        .map(|c| (c.code, c.retry_count))
}

async fn create_reset_token(test_app: &TestApp, user_id: Uuid, otp: &str, expires_at: Timestamp) {
    let context = Context::builder(test_app.begin_transaction().await).build();
    password_reset_repository::create(
        &context,
        password_reset_repository::NewPasswordResetToken {
            user_id,
            token: otp.to_string(),
            expires_at,
        },
    )
    .await
    .unwrap();
    context.commit().await.unwrap();
}

#[tokio::test]
async fn test_register_and_email_verification_flow() {
    let (producer, events) = RecordingProducer::ok();
    let test_app = TestApp::spawn_app_with_producer(Box::new(producer)).await;
    let client = Client::new();
    let base = test_app.base_url.as_str();

    // Validation failures
    for bad_email in ["invalid-email", ""] {
        let resp = client
            .post(format!("http://{base}/api/v1/auth/register/"))
            .json(&json!({ "email": bad_email, "password": "password123@" }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    // Successful registration does not sign in, queues verification email
    let payload = json!({
        "email": "newuser@example.com",
        "password": "password123@",
        "first_name": "John",
        "last_name": "Doe",
        "phone": "+11234567890"
    });
    let reg = client
        .post(format!("http://{base}/api/v1/auth/register/"))
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(reg.status(), StatusCode::ACCEPTED);
    assert!(cookies_of(&reg).is_empty());
    assert_eq!(events.lock().unwrap().len(), 1);

    // Unverified login returns 403 and rotates verification code
    let unverified_login = client
        .post(format!("http://{base}/api/v1/auth/login/"))
        .json(&json!({ "email": "newuser@example.com", "password": "password123@" }))
        .send()
        .await
        .unwrap();
    assert_eq!(unverified_login.status(), StatusCode::FORBIDDEN);

    let user_id = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        user_repository::find_by_email(&context, "newuser@example.com")
            .await
            .unwrap()
            .unwrap()
            .id
    };
    let (code, _) = stored_verify_code(&test_app, user_id).await.unwrap();

    // Resend verification hides unknown email and succeeds for pending account
    for email in ["nobody@example.com", "newuser@example.com"] {
        let resp = client
            .post(format!("http://{base}/api/v1/auth/resend-verification/"))
            .json(&json!({ "email": email }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    }
    let (fresh_code, _) = stored_verify_code(&test_app, user_id).await.unwrap();
    assert!(!code.is_empty());

    // Valid code confirms email, signs in, removes code, and queues welcome email
    let verified = client
        .post(format!("http://{base}/api/v1/auth/verify-email-code/"))
        .json(&json!({ "email": "newuser@example.com", "code": fresh_code }))
        .send()
        .await
        .unwrap();
    assert_eq!(verified.status(), StatusCode::OK);
    assert!(!cookies_of(&verified).is_empty());
    assert_eq!(verified.json::<Value>().await.unwrap()["signed_in"], true);
    assert!(stored_verify_code(&test_app, user_id).await.is_none());
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.contains("ProcessUserRegistration"))
    );

    // Duplicate confirmed email returns 409
    let dup = client
        .post(format!("http://{base}/api/v1/auth/register/"))
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(dup.status(), StatusCode::CONFLICT);

    // Wrong verification attempts exhaust and delete the code
    let reg2 = client
        .post(format!("http://{base}/api/v1/auth/register/"))
        .json(&json!({ "email": "wrongcode@example.com", "password": "password123@" }))
        .send()
        .await
        .unwrap();
    assert_eq!(reg2.status(), StatusCode::ACCEPTED);
    let user2_id = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        user_repository::find_by_email(&context, "wrongcode@example.com")
            .await
            .unwrap()
            .unwrap()
            .id
    };
    let (code2, _) = stored_verify_code(&test_app, user2_id).await.unwrap();
    let wrong = if code2 == "000000" {
        "111111"
    } else {
        "000000"
    };
    for attempt in 1..=my_axum::constant::RESET_OTP_MAX_ATTEMPTS {
        let resp = client
            .post(format!("http://{base}/api/v1/auth/verify-email-code/"))
            .json(&json!({ "email": "wrongcode@example.com", "code": wrong }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
        if attempt == 1 {
            assert_eq!(stored_verify_code(&test_app, user2_id).await.unwrap().1, 1);
        }
    }
    assert!(stored_verify_code(&test_app, user2_id).await.is_none());
    let expired = client
        .post(format!("http://{base}/api/v1/auth/verify-email-code/"))
        .json(&json!({ "email": "wrongcode@example.com", "code": code2 }))
        .send()
        .await
        .unwrap();
    assert_eq!(expired.status(), StatusCode::BAD_REQUEST);

    // Seeded admin is never overwritten by public registration
    my_axum::core::runbook::run_with_db(
        &test_app.setting,
        test_app.db.clone(),
        "create-admin",
        &[
            "--email".to_string(),
            "seeded-admin@example.com".to_string(),
        ],
    )
    .await
    .unwrap();
    let overwrite = client
        .post(format!("http://{base}/api/v1/auth/register/"))
        .json(&json!({ "email": "seeded-admin@example.com", "password": "password123@" }))
        .send()
        .await
        .unwrap();
    assert_eq!(overwrite.status(), StatusCode::CONFLICT);
    let context = Context::builder(test_app.begin_transaction().await).build();
    let admin = user_repository::find_by_email(&context, "seeded-admin@example.com")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(admin.role, my_axum::constant::ROLE_ADMIN);
    assert!(admin.password.is_empty());
}

#[tokio::test]
async fn test_login_refresh_and_logout_flow() {
    let test_app = TestApp::spawn_app().await;
    let client = Client::new();
    let base = test_app.base_url.as_str();

    // Seed a verified user (and a legacy mixed-case email to exercise fallback lookup)
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        fixture::create_verified_user(
            &context,
            UserCreateDTO {
                email: "login@example.com".to_string(),
                password: "password123@".to_string(),
                first_name: Some("Test".to_string()),
                last_name: Some("User".to_string()),
                phone: Some("+11234567890".to_string()),
                role: None,
            },
        )
        .await
        .unwrap();
        user_repository::create(
            &context,
            NewUser {
                email: "MixedCase@example.com".to_string(),
                password: my_axum::util::auth::password::hash_password_string("password123@")
                    .await
                    .unwrap(),
                email_verified_at: Some("2026-01-01T00:00:00Z".parse().unwrap()),
                role: "user".to_string(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
    }

    // Missing / empty / wrong password
    for (email, password, expected) in [
        ("nonexistent@example.com", "wrong", StatusCode::NOT_FOUND),
        ("", "", StatusCode::NOT_FOUND),
        ("login@example.com", "wrong", StatusCode::UNAUTHORIZED),
    ] {
        let resp = client
            .post(format!("http://{base}/api/v1/auth/login/"))
            .json(&json!({ "email": email, "password": password }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), expected);
    }

    // Mixed-case email fallback lookup works
    let mixed = client
        .post(format!("http://{base}/api/v1/auth/login/"))
        .json(&json!({ "email": "MixedCase@example.com", "password": "password123@" }))
        .send()
        .await
        .unwrap();
    assert_eq!(mixed.status(), StatusCode::OK);

    // Login with remember=true sets Max-Age cookies
    let login = client
        .post(format!("http://{base}/api/v1/auth/login/"))
        .json(&json!({ "email": "login@example.com", "password": "password123@" }))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::OK);
    let login_cookies = cookies_of(&login);
    assert!(login_cookies.len() >= 2);
    assert!(login_cookies.iter().any(|c| c.contains("access_token=")));
    assert!(login_cookies.iter().any(|c| c.contains("refresh_token=")));
    assert!(login_cookies.iter().all(|c| c.contains("Max-Age=")));

    let tokens: Value = login.json().await.unwrap();
    let refresh = tokens["refresh"].as_str().unwrap().to_string();
    assert!(!tokens["access"].as_str().unwrap().is_empty());

    // Refresh token is rejected as access token
    let as_access = client
        .get(format!("http://{base}/api/v1/user/profile/"))
        .bearer_auth(&refresh)
        .send()
        .await
        .unwrap();
    assert_eq!(as_access.status(), StatusCode::UNAUTHORIZED);

    // Parallel refreshes with same cookie both succeed and rotate token
    let refresh_url = format!("http://{base}/api/v1/auth/refresh-token/");
    let call_refresh = || {
        client
            .post(&refresh_url)
            .header("cookie", format!("refresh_token={refresh}"))
            .json(&json!({}))
            .send()
    };
    let (first, second) = tokio::join!(call_refresh(), call_refresh());
    let first = first.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(second.unwrap().status(), StatusCode::OK);
    let refreshed_cookies = cookies_of(&first);
    assert!(refreshed_cookies.len() >= 2);
    assert!(refreshed_cookies.iter().all(|c| c.contains("SameSite=Lax")));
    let rotated: Value = first.json().await.unwrap();
    assert_ne!(rotated["refresh"].as_str().unwrap(), refresh);

    // Explicit Authorization: Bearer header takes precedence over an access_token cookie
    let bearer_wins = client
        .get(format!("http://{base}/api/v1/user/profile/"))
        .bearer_auth(rotated["access"].as_str().unwrap())
        .header("cookie", "access_token=invalid_cookie_token")
        .send()
        .await
        .unwrap();
    assert_eq!(bearer_wins.status(), StatusCode::OK);

    // Invalid & missing refresh tokens return 401
    for body in [json!({ "refresh_token": "invalid_token" }), json!({})] {
        let resp = client.post(&refresh_url).json(&body).send().await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    // Login with remember=false keeps session cookies across refresh
    let session_login = client
        .post(format!("http://{base}/api/v1/auth/login/"))
        .json(&json!({
            "email": "login@example.com",
            "password": "password123@",
            "remember": false
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(session_login.status(), StatusCode::OK);
    assert!(
        cookies_of(&session_login)
            .iter()
            .all(|c| !c.contains("Max-Age"))
    );
    let session_refresh = session_login.json::<Value>().await.unwrap()["refresh"]
        .as_str()
        .unwrap()
        .to_string();
    let session_refreshed = client
        .post(&refresh_url)
        .json(&json!({ "refresh_token": session_refresh }))
        .send()
        .await
        .unwrap();
    assert_eq!(session_refreshed.status(), StatusCode::OK);
    assert!(
        cookies_of(&session_refreshed)
            .iter()
            .all(|c| !c.contains("Max-Age"))
    );

    // Logout clears both cookies
    let logout = client
        .post(format!("http://{base}/api/v1/auth/logout/"))
        .send()
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);
    let cleared = cookies_of(&logout);
    assert!(
        cleared
            .iter()
            .any(|c| c.contains("access_token=") && c.contains("Max-Age=0"))
    );
    assert!(
        cleared
            .iter()
            .any(|c| c.contains("refresh_token=") && c.contains("Max-Age=0"))
    );
}

#[tokio::test]
async fn test_profile_and_change_password_flow() {
    let test_app = TestApp::spawn_app().await;
    let client = Client::new();
    let base = test_app.base_url.as_str();
    let profile_url = format!("http://{base}/api/v1/user/profile/");
    let change_pw_url = format!("http://{base}/api/v1/auth/change-password/");

    // Unauthenticated access rejected
    assert_eq!(
        client.get(&profile_url).send().await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(&change_pw_url)
            .json(&json!({ "old_password": "old", "new_password": "new" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    // Sign up and inspect default profile + display_name fallback
    let tokens: Value = fixture::sign_up(
        &test_app,
        &json!({ "email": "display.name@example.com", "password": "oldpassword123@" }),
    )
    .await
    .json()
    .await
    .unwrap();
    let access = tokens["access"].as_str().unwrap().to_string();
    let old_refresh = tokens["refresh"].as_str().unwrap().to_string();

    let profile: Value = client
        .get(&profile_url)
        .bearer_auth(&access)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(profile["email"], "display.name@example.com");
    assert_eq!(profile["display_name"], "display.name");
    assert_eq!(profile["has_password"], true);
    assert_eq!(profile["google_linked"], false);

    // Update profile fields & display_name whitespace reset
    let updated: Value = client
        .patch(&profile_url)
        .bearer_auth(&access)
        .json(&json!({
            "first_name": "New",
            "last_name": "Profile",
            "phone": "+12222222222",
            "display_name": "Nick"
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(updated["first_name"], "New");
    assert_eq!(updated["last_name"], "Profile");
    assert_eq!(updated["phone"], "+12222222222");
    assert_eq!(updated["display_name"], "Nick");

    let reset_name: Value = client
        .patch(&profile_url)
        .bearer_auth(&access)
        .json(&json!({ "display_name": "   " }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(reset_name["display_name"], "New Profile");

    // Wrong old password rejected
    let resp = client
        .post(&change_pw_url)
        .bearer_auth(&access)
        .json(&json!({ "old_password": "wrong", "new_password": "newpassword456" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // Valid change-password signs out old sessions & updates login password
    let changed = client
        .post(&change_pw_url)
        .bearer_auth(&access)
        .json(&json!({ "old_password": "oldpassword123@", "new_password": "newpassword456" }))
        .send()
        .await
        .unwrap();
    assert_eq!(changed.status(), StatusCode::NO_CONTENT);
    assert_eq!(cookies_of(&changed).len(), 2);

    let old_refresh_resp = client
        .post(format!("http://{base}/api/v1/auth/refresh-token/"))
        .json(&json!({ "refresh_token": old_refresh }))
        .send()
        .await
        .unwrap();
    assert_eq!(old_refresh_resp.status(), StatusCode::UNAUTHORIZED);

    assert_eq!(
        client
            .post(format!("http://{base}/api/v1/auth/login/"))
            .json(&json!({ "email": "display.name@example.com", "password": "oldpassword123@" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(format!("http://{base}/api/v1/auth/login/"))
            .json(&json!({ "email": "display.name@example.com", "password": "newpassword456" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Passwordless account can set its first password without old_password
    let nopass_id = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        let user = user_repository::create(
            &context,
            NewUser {
                email: "nopass@example.com".to_string(),
                email_verified_at: Some("2026-01-01T00:00:00Z".parse().unwrap()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();
        user.id
    };
    let (nopass_access, _) = session_service::generate_token_pair(nopass_id, true)
        .await
        .unwrap();
    let nopass_profile: Value = client
        .get(&profile_url)
        .bearer_auth(&nopass_access)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(nopass_profile["has_password"], false);
    assert_eq!(
        client
            .post(&change_pw_url)
            .bearer_auth(&nopass_access)
            .json(&json!({ "new_password": "firstpassword1@" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        client
            .post(format!("http://{base}/api/v1/auth/login/"))
            .json(&json!({ "email": "nopass@example.com", "password": "firstpassword1@" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn test_forgot_and_reset_password_flow() {
    let (producer, events) = RecordingProducer::ok();
    let test_app = TestApp::spawn_app_with_producer(Box::new(producer)).await;
    let client = Client::new();
    let base = test_app.base_url.as_str();

    let tokens: Value = fixture::sign_up(
        &test_app,
        &json!({ "email": "reset@example.com", "password": "old_password123@", "first_name": "Reset" }),
    )
    .await
    .json()
    .await
    .unwrap();
    let old_refresh = tokens["refresh"].as_str().unwrap().to_string();
    let user_id = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        user_repository::find_by_email(&context, "reset@example.com")
            .await
            .unwrap()
            .unwrap()
            .id
    };

    // Forgot-password validation & enumeration protection
    for bad in ["invalid-email", ""] {
        assert_eq!(
            client
                .post(format!("http://{base}/api/v1/auth/forgot-password/"))
                .json(&json!({ "email": bad }))
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        client
            .post(format!("http://{base}/api/v1/auth/forgot-password/"))
            .json(&json!({ "email": "nonexistent@example.com" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );

    // Forgot-password happy path publishes email task and persists OTP
    let events_before = events.lock().unwrap().len();
    let forgot = client
        .post(format!("http://{base}/api/v1/auth/forgot-password/"))
        .json(&json!({ "email": "reset@example.com" }))
        .send()
        .await
        .unwrap();
    assert_eq!(forgot.status(), StatusCode::NO_CONTENT);
    assert_eq!(events.lock().unwrap().len(), events_before + 1);

    let otp = {
        let context = Context::builder(test_app.begin_transaction().await).build();
        password_reset_repository::find_by_user_id(&context, user_id)
            .await
            .unwrap()
            .unwrap()
            .token
    };

    // Verify reset OTP counts wrong attempts and keeps token valid for reset step
    let verify_url = format!("http://{base}/api/v1/auth/verify-reset-otp/");
    let wrong_otp = if otp == "000000" { "111111" } else { "000000" };
    assert_eq!(
        client
            .post(&verify_url)
            .json(&json!({ "email": "reset@example.com", "otp": wrong_otp }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        client
            .post(&verify_url)
            .json(&json!({ "email": "reset@example.com", "otp": otp }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::NO_CONTENT
    );
    {
        let context = Context::builder(test_app.begin_transaction().await).build();
        assert_eq!(
            password_reset_repository::find_by_token(&context, &otp)
                .await
                .unwrap()
                .unwrap()
                .retry_count,
            1
        );
    }

    // Reset-password validation errors
    let reset_url = format!("http://{base}/api/v1/auth/reset-password/");
    for body in [
        json!({ "email": "invalid-email", "otp": otp, "new_password": "new_password456" }),
        json!({ "email": "reset@example.com", "otp": otp, "new_password": "" }),
        json!({ "email": "reset@example.com", "otp": "wrong_otp", "new_password": "new_password456" }),
    ] {
        assert_eq!(
            client
                .post(&reset_url)
                .json(&body)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
    }

    // Valid reset updates password and revokes every session
    let reset = client
        .post(&reset_url)
        .json(
            &json!({ "email": "reset@example.com", "otp": otp, "new_password": "new_password456" }),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(reset.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        client
            .post(format!("http://{base}/api/v1/auth/refresh-token/"))
            .json(&json!({ "refresh_token": old_refresh }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        client
            .post(format!("http://{base}/api/v1/auth/login/"))
            .json(&json!({ "email": "reset@example.com", "password": "new_password456" }))
            .send()
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );

    // Expired OTP returns 400 with "expired"
    create_reset_token(
        &test_app,
        user_id,
        "999999",
        Timestamp::now() - SignedDuration::from_mins(1),
    )
    .await;
    let expired = client
        .post(&reset_url)
        .json(&json!({ "email": "reset@example.com", "otp": "999999", "new_password": "new_password789" }))
        .send()
        .await
        .unwrap();
    assert_eq!(expired.status(), StatusCode::BAD_REQUEST);
    assert!(
        expired.json::<Value>().await.unwrap()["message"]
            .as_str()
            .unwrap()
            .contains("expired")
    );

    // Missing producer and failing producer both return 500 on forgot-password
    for app in [
        TestApp::spawn_app().await,
        TestApp::spawn_app_with_producer(Box::new(RecordingProducer::failing())).await,
    ] {
        let context = Context::builder(app.begin_transaction().await).build();
        fixture::create_verified_user(
            &context,
            UserCreateDTO {
                email: "mailfail@example.com".to_string(),
                password: "password123@".to_string(),
                first_name: None,
                last_name: None,
                phone: None,
                role: None,
            },
        )
        .await
        .unwrap();
        context.commit().await.unwrap();

        let resp = client
            .post(format!(
                "http://{}/api/v1/auth/forgot-password/",
                app.base_url
            ))
            .json(&json!({ "email": "mailfail@example.com" }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[tokio::test]
async fn test_google_oauth_flow() {
    let test_app = TestApp::spawn_app().await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();
    let base = test_app.base_url.as_str();

    let query_value = |url: &str, name: &str| -> String {
        let query = url.split_once('?').map(|(_, q)| q).unwrap_or_default();
        form_urlencoded::parse(query.as_bytes())
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
            .unwrap()
    };

    // Start OAuth redirects by config and preserves safe redirect_to cookie
    let start_resp = client
        .get(format!(
            "http://{base}/api/v1/auth/google/?redirect_to=%2Fadmin"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(start_resp.status(), StatusCode::SEE_OTHER);
    let location = start_resp.headers()["location"]
        .to_str()
        .unwrap()
        .to_string();
    if Setting::new().google_client_id.is_some() {
        assert!(location.starts_with("https://accounts.google.com/"));
        assert!(
            cookies_of(&start_resp)
                .iter()
                .any(|c| c.starts_with("google_oauth_redirect=/admin;"))
        );
    } else {
        assert_eq!(
            location,
            "/auth/login?error=google_unavailable&redirectTo=%2Fadmin"
        );
    }

    // Callback signs in (first time creates, second time links existing)
    for _ in 0..2 {
        let resp = client
            .get(format!("http://{base}/api/v1/auth/google/"))
            .send()
            .await
            .unwrap();
        let state = query_value(resp.headers()["location"].to_str().unwrap(), "state");
        let cb = client
            .get(format!(
                "http://{base}/api/v1/auth/google/callback/?code=code&state={state}"
            ))
            .header("cookie", format!("google_oauth_state={state}"))
            .send()
            .await
            .unwrap();
        assert_eq!(cb.status(), StatusCode::OK);
        assert!(
            cookies_of(&cb)
                .iter()
                .any(|c| c.starts_with("access_token="))
        );
    }

    // Callback honours safe redirect cookie and rejects unsafe paths
    for (cookie_val, expected_target) in [
        ("/admin/users?q=a", "/admin/users?q=a"),
        ("//evil.com", "/"),
        ("https://evil.com", "/"),
        ("/\\evil.com", "/"),
        ("/\"</script>", "/"),
    ] {
        let resp = client
            .get(format!("http://{base}/api/v1/auth/google/"))
            .send()
            .await
            .unwrap();
        let state = query_value(resp.headers()["location"].to_str().unwrap(), "state");
        let page = client
            .get(format!(
                "http://{base}/api/v1/auth/google/callback/?code=code&state={state}"
            ))
            .header(
                "cookie",
                format!("google_oauth_state={state}; google_oauth_redirect={cookie_val}"),
            )
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            page.contains(&format!(r#"location.replace("{expected_target}")"#)),
            "redirect `{cookie_val}` should resolve to `{expected_target}`"
        );
    }

    // Forged state redirects with error
    let forged = client
        .get(format!(
            "http://{base}/api/v1/auth/google/callback/?code=x&state=forged"
        ))
        .header("cookie", "google_oauth_state=real")
        .send()
        .await
        .unwrap();
    assert_eq!(forged.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        forged.headers()["location"],
        "/auth/login?error=google_failed"
    );
}

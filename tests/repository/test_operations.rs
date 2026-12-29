use crate::setup::app::TestApp;
use my_axum::{
    core::{context::Context, db::filter::FieldFilter},
    repository::{auth::*, *},
};
use uuid::Uuid;

const EXPIRY: &str = "2099-01-01T00:00:00Z";

async fn setup() -> color_eyre::Result<(TestApp, Context, Uuid)> {
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user = user_repository::create(
        &context,
        user_repository::NewUser {
            email: "owner@example.test".into(),
            role: "user".into(),
            ..Default::default()
        },
    )
    .await?;
    Ok((app, context, user.id))
}

// Exercise the same public contract with a real row from each table.
macro_rules! check_repository {
    ($repo:ident, $filter:ident, $params:ident, $changes:ident,
     |$owner:ident| $new:expr, $field:ident = $value:expr) => {
        #[tokio::test]
        async fn $repo() -> color_eyre::Result<()> {
            use $repo::*;
            let (_app, context, $owner) = setup().await?;
            let row = create(&context, $new).await?;
            let selected = $filter {
                ids: Some(&[row.id]),
                ..Default::default()
            };
            let empty = $filter {
                ids: Some(&[]),
                ..Default::default()
            };
            assert!(find_one(&context, empty).await?.is_none());
            assert!(find_many(&context, empty).await?.is_empty());
            assert_eq!(count(&context, empty).await?, 0);
            assert_eq!(count(&context, selected).await?, 1);
            assert_eq!(find_one(&context, selected).await?.unwrap().id, row.id);
            assert_eq!(find_many(&context, selected).await?.len(), 1);
            let mut params = $params::default();
            params.filter = selected;
            params.page_size = Some(1);
            params.page = Some(2);
            let (page, total) = search(&context, &params).await?;
            assert!(page.is_empty());
            assert_eq!(total, 1);

            let patch = || $changes::default().$field($value);
            assert!(
                update_many(&context, Default::default(), patch())
                    .await
                    .is_err()
            );
            update_many(&context, empty, patch()).await?;
            assert_eq!(
                find_by_id(&context, row.id).await?.unwrap().$field,
                row.$field
            );
            let updated = update(&context, row.id, patch()).await?;
            assert_ne!(updated.$field, row.$field);
            assert_eq!(updated.$field, $value);
            assert!(delete_many(&context, Default::default()).await.is_err());
            delete_many(&context, empty).await?;
            assert_eq!(count(&context, selected).await?, 1);
            delete_many(&context, selected).await?;
            assert!(find_by_id(&context, row.id).await?.is_none());
            Ok(())
        }
    };
}

check_repository!(
    user_repository,
    UserFilter,
    UserSearchParams,
    UserChangeset,
    |_owner| NewUser {
        email: "second@example.test".into(),
        role: "user".into(),
        ..Default::default()
    },
    phone = Some("123".to_string())
);
check_repository!(
    upload_repository,
    UploadFilter,
    UploadSearchParams,
    UploadChangeset,
    |user_id| NewUpload {
        user_id,
        object_key: "sample".into(),
        ..Default::default()
    },
    size = 42
);
check_repository!(
    folder_repository,
    FolderFilter,
    FolderSearchParams,
    FolderChangeset,
    |user_id| NewFolder {
        user_id,
        parent_id: None,
        name: "docs".into()
    },
    share_token = Some("shared".to_string())
);
check_repository!(
    system_config_repository,
    SystemConfigFilter,
    SystemConfigSearchParams,
    SystemConfigChangeset,
    |_owner| NewSystemConfig {
        key: "sample".into(),
        value: "1".into()
    },
    value = "2".to_string()
);
check_repository!(
    drive_account_repository,
    DriveAccountFilter,
    DriveAccountSearchParams,
    DriveAccountChangeset,
    |user_id| NewDriveAccount {
        user_id,
        email: "drive@example.test".into(),
        refresh_token: "old".into()
    },
    refresh_token = "new".to_string()
);
check_repository!(
    feedback_repository,
    FeedbackFilter,
    FeedbackSearchParams,
    FeedbackChangeset,
    |user_id| NewFeedback {
        user_id,
        kind: "bug".into(),
        status: "open".into(),
        title: "title".into(),
        message: "body".into(),
        page_url: String::new(),
        user_agent: String::new()
    },
    admin_note = "note".to_string()
);
check_repository!(
    email_verify_code_repository,
    EmailVerifyCodeFilter,
    EmailVerifyCodeSearchParams,
    EmailVerifyCodeChangeset,
    |user_id| NewEmailVerifyCode {
        user_id,
        code: "123456".into(),
        expires_at: EXPIRY.into()
    },
    retry_count = 1
);
check_repository!(
    password_reset_repository,
    PasswordResetTokenFilter,
    PasswordResetTokenSearchParams,
    PasswordResetTokenChangeset,
    |user_id| NewPasswordResetToken {
        user_id,
        token: "reset".into(),
        expires_at: EXPIRY.into()
    },
    retry_count = 2
);
check_repository!(
    passkey_repository,
    PasskeyFilter,
    PasskeySearchParams,
    PasskeyChangeset,
    |user_id| NewPasskey {
        user_id,
        user_handle: Uuid::now_v7(),
        credential_id: "key".into(),
        name: "device".into(),
        credential: "data".into()
    },
    last_used_at = Some(EXPIRY.to_string())
);
check_repository!(
    passkey_challenge_repository,
    PasskeyChallengeFilter,
    PasskeyChallengeSearchParams,
    PasskeyChallengeChangeset,
    |user_id| NewPasskeyChallenge {
        user_id: Some(user_id),
        token: "challenge".into(),
        state: "state".into(),
        expires_at: EXPIRY.into()
    },
    user_id = None
);
check_repository!(
    refresh_token_repository,
    RefreshTokenFilter,
    RefreshTokenSearchParams,
    RefreshTokenChangeset,
    |user_id| NewRefreshToken {
        user_id,
        token: "refresh".into(),
        device_info: Some("device".into()),
        expires_at: EXPIRY.into(),
        ..Default::default()
    },
    device_info = None
);
check_repository!(
    user_session_repository,
    UserSessionFilter,
    UserSessionSearchParams,
    UserSessionChangeset,
    |user_id| NewUserSession {
        user_id,
        device_info: None,
        ip_address: None,
        city: None,
        country: Some("VN".into()),
        expires_at: EXPIRY.into()
    },
    country = None
);

#[tokio::test]
async fn nullable_predicates_scope_reads_writes_and_deletes() -> color_eyre::Result<()> {
    use user_session_repository::*;
    let (_app, context, user_id) = setup().await?;
    for country in [None, Some("VN".to_string())] {
        create(
            &context,
            NewUserSession {
                user_id,
                country,
                city: None,
                device_info: Some("desktop".into()),
                ip_address: None,
                expires_at: EXPIRY.into(),
            },
        )
        .await?;
    }
    let ids: Vec<_> = find_many(&context, Default::default())
        .await?
        .into_iter()
        .map(|s| s.id)
        .collect();
    let filter = UserSessionFilter {
        ids: Some(&ids),
        country: FieldFilter::IsNotNull,
        city: FieldFilter::IsNull,
        ..Default::default()
    };
    let row = find_one(&context, filter).await?.unwrap();
    assert_eq!(row.country.as_deref(), Some("VN"));
    update_many(
        &context,
        filter,
        UserSessionChangeset::default()
            .city(Some("Hue".into()))
            .country(None),
    )
    .await?;
    let updated = find_by_id(&context, row.id).await?.unwrap();
    assert_eq!(updated.country, None);
    assert_eq!(updated.device_info, row.device_info);
    assert_eq!(updated.expires_at, row.expires_at);
    assert_eq!(count(&context, filter).await?, 0);
    delete_many(
        &context,
        UserSessionFilter {
            city: FieldFilter::Value("Hue"),
            country: FieldFilter::IsNull,
            ..filter
        },
    )
    .await?;
    let remaining = find_many(&context, Default::default()).await?;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].city, None);
    Ok(())
}

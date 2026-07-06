use crate::setup::app::TestApp;
use my_axum::{
    core::context::Context,
    repository::{auth::*, *},
};
use uuid::Uuid;

const EXPIRY: jiff::Timestamp = jiff::Timestamp::constant(4_070_908_800, 0); // 2099-01-01 UTC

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
    ($repo:ident, $filter:ident, $params:ident, $changeset:ident,
     |$owner:ident| $new:expr, $field:ident = $value:expr) => {
        #[tokio::test]
        async fn $repo() -> color_eyre::Result<()> {
            use $repo::*;
            let (_app, context, $owner) = setup().await?;
            assert!(bulk_create(&context, Vec::new()).await?.is_empty());
            let row = create(&context, $new).await?;
            let selected = $filter {
                ids: Some(&[row.id]),
                ..Default::default()
            };
            let empty = $filter {
                ids: Some(&[]),
                ..Default::default()
            };
            let mut empty_params = $params::default();
            empty_params.filter = empty;
            assert_eq!(search(&context, &empty_params).await?.1, 0);
            let mut params = $params::default();
            params.filter = selected;
            params.page_size = Some(0);
            let (rows, total) = search(&context, &params).await?;
            assert!(rows.is_empty());
            assert_eq!(total, 1);
            params.page_size = None;
            let (rows, total) = search(&context, &params).await?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id, row.id);
            assert_eq!(total, 1);
            params.page_size = Some(1);
            params.page = Some(2);
            let (page, total) = search(&context, &params).await?;
            assert!(page.is_empty());
            assert_eq!(total, 1);

            let patch = || {
                let mut changeset = $changeset::default();
                changeset.$field = Some($value);
                changeset
            };
            bulk_update(&context, &[], patch()).await?;
            assert_eq!(
                find_by_id(&context, row.id).await?.unwrap().$field,
                row.$field
            );
            let updated = update(&context, row.id, patch()).await?;
            assert_ne!(updated.$field, row.$field);
            assert_eq!(updated.$field, $value);
            bulk_delete(&context, &[]).await?;
            assert!(find_by_id(&context, row.id).await?.is_some());
            bulk_delete(&context, &[row.id]).await?;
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
        expires_at: EXPIRY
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
        expires_at: EXPIRY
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
    last_used_at = Some(EXPIRY)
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
        expires_at: EXPIRY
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
        expires_at: EXPIRY,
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
        expires_at: EXPIRY
    },
    country = None
);

#[tokio::test]
async fn nullable_predicates_scope_reads_writes_and_deletes() -> color_eyre::Result<()> {
    use user_session_repository::*;
    let (_app, context, user_id) = setup().await?;
    let created = bulk_create(
        &context,
        [None, Some("VN".to_string())]
            .into_iter()
            .map(|country| NewUserSession {
                user_id,
                country,
                city: None,
                device_info: Some("desktop".into()),
                ip_address: None,
                expires_at: EXPIRY,
            })
            .collect(),
    )
    .await?;
    assert_eq!(created.len(), 2);
    let ids: Vec<_> = search(&context, &Default::default())
        .await?
        .0
        .into_iter()
        .map(|s| s.id)
        .collect();
    let filter = UserSessionFilter {
        ids: Some(&ids),
        country: Some(Some("VN")),
        city: Some(None),
        ..Default::default()
    };
    let row = search(
        &context,
        &UserSessionSearchParams {
            filter,
            ..Default::default()
        },
    )
    .await?
    .0
    .into_iter()
    .next()
    .unwrap();
    assert_eq!(row.country.as_deref(), Some("VN"));
    bulk_update(
        &context,
        &[row.id],
        UserSessionChangeset {
            city: Some(Some("Hue".into())),
            country: Some(None),
            ..Default::default()
        },
    )
    .await?;
    let updated = find_by_id(&context, row.id).await?.unwrap();
    assert_eq!(updated.country, None);
    assert_eq!(updated.device_info, row.device_info);
    assert_eq!(updated.expires_at, row.expires_at);
    assert_eq!(
        search(
            &context,
            &UserSessionSearchParams {
                filter,
                page_size: Some(0),
                ..Default::default()
            },
        )
        .await?
        .1,
        0
    );
    let (matched, _) = search(
        &context,
        &UserSessionSearchParams {
            filter: UserSessionFilter {
                city: Some(Some("Hue")),
                country: Some(None),
                ..filter
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(matched.len(), 1);
    bulk_delete(&context, &[matched[0].id]).await?;
    let (remaining, _) = search(&context, &Default::default()).await?;
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].city, None);
    Ok(())
}

#[tokio::test]
async fn feedback_search_counts_text_matches_before_pagination_and_filters_enums_exactly()
-> color_eyre::Result<()> {
    use feedback_repository::*;
    let (_app, context, user_id) = setup().await?;
    for title in ["first report", "second report", "unrelated"] {
        create(
            &context,
            NewFeedback {
                user_id,
                kind: "bug".into(),
                status: "in_progress".into(),
                title: title.into(),
                message: "body".into(),
                page_url: String::new(),
                user_agent: String::new(),
            },
        )
        .await?;
    }
    let mut params = FeedbackSearchParams {
        filter: FeedbackFilter {
            title: Some("port"),
            status: Some("in_progress"),
            ..Default::default()
        },
        page: Some(1),
        page_size: Some(1),
    };
    let (rows, total) = search(&context, &params).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(total, 2);
    params.filter.status = Some("progress");
    assert_eq!(search(&context, &params).await?.1, 0);
    Ok(())
}

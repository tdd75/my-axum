use axum::http::StatusCode;
use my_axum::{
    core::{
        context::Context,
        db::uow::new_transaction,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    repository::user_repository::{self, NewUser, UserChangeset},
};

use crate::setup::app::TestApp;

#[tokio::test]
async fn test_uow_commit_rollback_and_escaped_handle() -> color_eyre::Result<()> {
    let app = TestApp::spawn_db_only().await;
    let state = app.create_app_state();

    // Commit on Ok
    let ok: Result<ResponseDTO<()>, ErrorDTO> = new_transaction(&state, None, None, |context| {
        Box::pin(async move {
            user_repository::create(
                context,
                NewUser {
                    email: "uow-commit@example.com".to_string(),
                    password: "original".to_string(),
                    ..Default::default()
                },
            )
            .await
            .map_err(ErrorDTO::map_internal_error)?;
            Ok(ResponseDTO::new(StatusCode::CREATED, ()))
        })
    })
    .await;
    assert!(ok.is_ok());

    // Rollback on client error
    let err: Result<ResponseDTO<()>, ErrorDTO> = new_transaction(&state, None, None, |context| {
        Box::pin(async move {
            user_repository::create(
                context,
                NewUser {
                    email: "uow-rollback@example.com".to_string(),
                    password: "password".to_string(),
                    ..Default::default()
                },
            )
            .await
            .map_err(ErrorDTO::map_internal_error)?;
            Err(ErrorDTO::new(StatusCode::CONFLICT, "rollback".to_string()))
        })
    })
    .await;
    assert_eq!(err.unwrap_err().status, StatusCode::CONFLICT);

    // Changeset update rolls back on 500 while forwarding user + locale
    let user = {
        let context = Context::builder(app.begin_transaction().await).build();
        assert!(
            user_repository::find_by_email(&context, "uow-rollback@example.com")
                .await?
                .is_none()
        );
        user_repository::find_by_email(&context, "uow-commit@example.com")
            .await?
            .unwrap()
    };
    let user_id = user.id;
    let server_err: Result<(), ErrorDTO> =
        new_transaction(&state, Some(user), Some("vi".into()), |context| {
            Box::pin(async move {
                assert_eq!(context.locale, "vi");
                let updated = user_repository::update(
                    context,
                    user_id,
                    UserChangeset {
                        password: Some("changed".into()),
                        ..Default::default()
                    },
                )
                .await?;
                assert_eq!(
                    (updated.updated_user_id, updated.password.as_str()),
                    (Some(user_id), "changed")
                );
                Err(ErrorDTO::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "rollback".into(),
                ))
            })
        })
        .await;
    assert_eq!(
        server_err.unwrap_err().status,
        StatusCode::INTERNAL_SERVER_ERROR
    );

    {
        let context = Context::builder(app.begin_transaction().await).build();
        let saved = user_repository::find_by_id(&context, user_id)
            .await?
            .unwrap();
        assert_eq!(
            (saved.password.as_str(), saved.updated_user_id),
            ("original", None)
        );
    }

    // Escaped transaction handle prevents commit
    let escaped: Result<_, ErrorDTO> = new_transaction(&state, None, None, |context| {
        Box::pin(async move { Ok(context.txn()) })
    })
    .await;
    assert_eq!(
        escaped.err().unwrap().status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    Ok(())
}

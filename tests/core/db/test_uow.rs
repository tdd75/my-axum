use axum::http::StatusCode;
use my_axum::{
    core::{
        context::Context,
        db::uow::new_transaction,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    repository::user_repository::{self, NewUser},
};

use crate::setup::app::TestApp;

#[tokio::test]
async fn test_new_transaction_commits_successful_result() {
    let test_app = TestApp::spawn_db_only().await;
    let app_state = test_app.create_app_state();

    let result: Result<ResponseDTO<()>, ErrorDTO> =
        new_transaction(&app_state, None, None, |context| {
            Box::pin(async move {
                user_repository::create(
                    context,
                    NewUser {
                        email: "uow-commit@example.com".to_string(),
                        password: "password".to_string(),
                        ..Default::default()
                    },
                )
                .await
                .map_err(ErrorDTO::map_internal_error)?;

                Ok(ResponseDTO::new(StatusCode::CREATED, ()))
            })
        })
        .await;

    assert!(result.is_ok());

    let context = Context::builder(test_app.begin_transaction().await).build();
    assert!(
        user_repository::find_by_email(&context, "uow-commit@example.com")
            .await
            .unwrap()
            .is_some()
    );
    context.rollback().await.unwrap();
}

#[tokio::test]
async fn test_new_transaction_rolls_back_failed_result() {
    let test_app = TestApp::spawn_db_only().await;
    let app_state = test_app.create_app_state();

    let result: Result<ResponseDTO<()>, ErrorDTO> =
        new_transaction(&app_state, None, None, |context| {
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

    assert_eq!(result.unwrap_err().status, StatusCode::CONFLICT);

    let context = Context::builder(test_app.begin_transaction().await).build();
    assert!(
        user_repository::find_by_email(&context, "uow-rollback@example.com")
            .await
            .unwrap()
            .is_none()
    );
    context.rollback().await.unwrap();
}

#[tokio::test]
async fn changeset_rolls_back_on_server_error() -> color_eyre::Result<()> {
    use my_axum::repository::user_repository::UserChangeset;

    let app = TestApp::spawn_db_only().await;
    let state = app.create_app_state();
    let context = Context::builder(app.begin_transaction().await).build();
    let user = user_repository::create(
        &context,
        NewUser {
            email: "rollback-update@example.com".into(),
            password: "original".into(),
            ..Default::default()
        },
    )
    .await?;
    context.commit().await?;
    let id = user.id;
    let result: Result<(), ErrorDTO> =
        new_transaction(&state, Some(user), Some("vi".into()), |context| {
            Box::pin(async move {
                assert_eq!(context.locale, "vi");
                let changes = UserChangeset::default().password("changed".into());
                let updated = user_repository::update(context, id, changes).await?;
                assert_eq!(updated.updated_user_id, Some(id));
                assert_eq!(updated.password, "changed");
                Err(ErrorDTO::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "rollback".into(),
                ))
            })
        })
        .await;
    assert_eq!(
        result.unwrap_err().status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    let context = Context::builder(app.begin_transaction().await).build();
    let saved = user_repository::find_by_id(&context, id).await?.unwrap();
    assert_eq!(saved.password, "original");
    assert_eq!(saved.updated_user_id, None);
    Ok(())
}

#[tokio::test]
async fn transaction_cannot_commit_with_an_escaped_handle() {
    let app = TestApp::spawn_db_only().await;
    let result: Result<_, ErrorDTO> =
        new_transaction(&app.create_app_state(), None, None, |context| {
            Box::pin(async move { Ok(context.txn()) })
        })
        .await;
    assert_eq!(
        result.err().unwrap().status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

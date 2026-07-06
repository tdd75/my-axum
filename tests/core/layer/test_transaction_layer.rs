use axum::{
    Router,
    body::Body,
    extract::Extension,
    http::{Request, StatusCode},
    middleware,
    routing::get,
};
use my_axum::core::{context::Context, layer::transaction_layer::transaction_middleware};
use my_axum::repository::user_repository::{self, NewUser};
use tower::ServiceExt;

use crate::setup::app::TestApp;

#[tokio::test]
async fn test_transaction_middleware_commit_rollback_and_statuses() {
    let test_app = TestApp::spawn_db_only().await;
    let app_state = test_app.create_app_state();

    let app =
        Router::new()
            .route(
                "/commit",
                get(|Extension(ctx): Extension<Context>| async move {
                    assert!(ctx.user.is_none());
                    user_repository::create(
                        &ctx,
                        NewUser {
                            email: "middleware-commit@example.com".to_string(),
                            password: "password".to_string(),
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap();
                    StatusCode::CREATED
                }),
            )
            .route(
                "/rollback",
                get(|Extension(ctx): Extension<Context>| async move {
                    user_repository::create(
                        &ctx,
                        NewUser {
                            email: "middleware-rollback@example.com".to_string(),
                            password: "password".to_string(),
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap();
                    StatusCode::BAD_REQUEST
                }),
            )
            .route(
                "/redirect",
                get(|Extension(ctx): Extension<Context>| async move {
                    let _clone = ctx.clone();
                    StatusCode::FOUND
                }),
            )
            .route(
                "/error",
                get(|Extension(_ctx): Extension<Context>| async move {
                    StatusCode::INTERNAL_SERVER_ERROR
                }),
            )
            .route_layer(middleware::from_fn_with_state(
                app_state.clone(),
                transaction_middleware,
            ))
            .with_state(app_state);

    for (path, expected) in [
        ("/commit", StatusCode::CREATED),
        ("/rollback", StatusCode::BAD_REQUEST),
        ("/redirect", StatusCode::FOUND),
        ("/error", StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), expected, "path={path}");
    }

    let context = Context::builder(test_app.begin_transaction().await).build();
    assert!(
        user_repository::find_by_email(&context, "middleware-commit@example.com")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        user_repository::find_by_email(&context, "middleware-rollback@example.com")
            .await
            .unwrap()
            .is_none()
    );
    context.rollback().await.unwrap();
}

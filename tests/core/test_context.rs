use crate::setup::app::TestApp;
use my_axum::core::context::Context;
use my_axum::repository::user_repository::{self, NewUser};

#[tokio::test]
async fn test_context_builder_clone_and_commit() {
    let test_app = TestApp::spawn_db_only().await;

    // Defaults and custom locale
    let ctx = Context::builder(test_app.begin_transaction().await).build();
    assert!(ctx.user.is_none() && ctx.producer.is_none());
    assert_eq!(ctx.locale, "en");
    ctx.commit().await.unwrap();

    let vi_ctx = Context::builder(test_app.begin_transaction().await)
        .locale("vi")
        .build();
    assert_eq!(vi_ctx.locale, "vi");
    vi_ctx.rollback().await.unwrap();

    // Clone shares transaction handle and blocks commit while live
    let ctx = Context::builder(test_app.begin_transaction().await).build();
    let cloned = ctx.clone();
    user_repository::create(
        &ctx,
        NewUser {
            email: "context-clone@example.com".to_string(),
            password: "password".to_string(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        user_repository::find_by_email(&cloned, "context-clone@example.com")
            .await
            .unwrap()
            .is_some()
    );
    assert!(ctx.commit().await.is_err());
    drop(cloned);
}

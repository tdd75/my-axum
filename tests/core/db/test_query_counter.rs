use my_axum::core::db::query_counter::{current, increment, scope};

#[test]
fn returns_zero_outside_scope() {
    increment();

    assert_eq!(current(), 0);
}

#[tokio::test]
async fn counts_queries_inside_scope() {
    let count = scope(async {
        increment();
        increment();
        current()
    })
    .await;

    assert_eq!(count, 2);
    assert_eq!(current(), 0);
}

#[tokio::test]
async fn raw_writes_are_counted_and_rollback_is_isolated() -> color_eyre::Result<()> {
    use crate::setup::app::TestApp;
    use toasty::{Executor, sql::statement};

    let app = TestApp::spawn_db_only().await;
    let mut db = app.create_app_state().db;
    scope(async {
        statement("CREATE TABLE counters (value INTEGER)")
            .exec(&mut db)
            .await?;
        let mut txn = db.begin_transaction().await?;
        assert!(txn.transaction().await.is_err());
        statement("INSERT INTO counters VALUES (1)")
            .exec(&mut txn)
            .await?;
        assert!(txn.clone().rollback().await.is_err());
        txn.rollback().await?;
        assert_eq!(statement("DELETE FROM counters").exec(&mut db).await?, 0);
        assert_eq!(current(), 3);
        Ok(())
    })
    .await
}

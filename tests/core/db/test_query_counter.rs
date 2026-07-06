use crate::setup::app::TestApp;
use my_axum::core::db::query_counter::{current, increment, scope, sql_time};
use toasty::{Executor, sql::statement};

#[tokio::test]
async fn test_query_counter_scoping_and_raw_sql_rollback() -> color_eyre::Result<()> {
    increment();
    assert_eq!(current(), 0);

    let count = scope(async {
        increment();
        increment();
        current()
    })
    .await;
    assert_eq!((count, current()), (2, 0));

    let app = TestApp::spawn_db_only().await;
    let mut db = app.create_app_state().db;
    scope(async {
        statement("CREATE TABLE counters (value INTEGER)")
            .exec(&mut db)
            .await?;
        let first = sql_time();
        assert!(!first.is_zero());
        let mut txn = db.begin_transaction().await?;
        assert!(txn.transaction().await.is_err());
        statement("INSERT INTO counters VALUES (1)")
            .exec(&mut txn)
            .await?;
        assert!(sql_time() > first);
        assert!(txn.clone().rollback().await.is_err());
        txn.rollback().await?;
        assert_eq!(statement("DELETE FROM counters").exec(&mut db).await?, 0);
        assert_eq!(current(), 3);
        Ok(())
    })
    .await
}

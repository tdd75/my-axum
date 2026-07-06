use my_axum::{core::db::backup, util::storage::Storage};

const PREFIX: &str = "postgres/example.com/";

#[tokio::test]
async fn test_backup_prefix_list_prune_and_empty_restore() {
    assert_eq!(
        backup::prefix("https://dev.example.com"),
        "postgres/dev.example.com/"
    );
    assert_eq!(
        backup::prefix("http://localhost:8000"),
        "postgres/localhost/"
    );

    let empty = Storage::memory("http://localhost").unwrap();
    let err = backup::restore("postgresql://unused", &empty, PREFIX, None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("No backups found"));

    let storage = Storage::memory("http://localhost").unwrap();
    for key in [
        "postgres/example.com/20260101-200000.dump",
        "postgres/example.com/20260103-200000.dump",
        "postgres/example.com/20260102-200000.dump",
        "postgres/example.com/notes.txt",
        "postgres/localhost/20260104-200000.dump",
    ] {
        storage
            .operator()
            .write(key, b"dump".to_vec())
            .await
            .unwrap();
    }

    assert_eq!(
        backup::list(&storage, PREFIX).await.unwrap(),
        [
            "postgres/example.com/20260103-200000.dump",
            "postgres/example.com/20260102-200000.dump",
            "postgres/example.com/20260101-200000.dump",
        ]
    );

    backup::prune(&storage, PREFIX, 2).await.unwrap();
    assert_eq!(
        backup::list(&storage, PREFIX).await.unwrap(),
        [
            "postgres/example.com/20260103-200000.dump",
            "postgres/example.com/20260102-200000.dump",
        ]
    );
}

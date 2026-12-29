use my_axum::{
    core::{context::Context, db::filter::FieldFilter},
    repository::{
        folder_repository,
        upload_repository::{self, NewUpload, UploadChangeset, UploadSearchParams},
    },
};
use uuid::Uuid;

use crate::setup::app::TestApp;

#[tokio::test]
async fn upload_changeset_updates_only_set_fields_clears_nulls_and_handles_empty()
-> color_eyre::Result<()> {
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user_id = Uuid::now_v7();
    let folder = folder_repository::create(
        &context,
        folder_repository::NewFolder {
            user_id,
            parent_id: None,
            name: "Docs".to_string(),
        },
    )
    .await?;

    let upload = upload_repository::create(
        &context,
        NewUpload {
            user_id,
            kind: "file".to_string(),
            object_key: "file/partial.txt".to_string(),
            folder_id: Some(folder.id),
            name: Some("old.txt".to_string()),
            share_token: Some("tok-1".to_string()),
            content_type: "text/plain".to_string(),
            size: 10,
            status: "attached".to_string(),
            ..Default::default()
        },
    )
    .await?;

    // Partial update: rename with NFD accents and clear share_token while preserving folder_id & size.
    let updated = upload_repository::update(
        &context,
        upload.id,
        UploadChangeset::default()
            .name(Some("Ngu\u{031b}o\u{031b}\u{0300}i.txt".to_string()))
            .share_token(None),
    )
    .await?;
    assert_eq!(updated.name.as_deref(), Some("Người.txt"));
    assert_eq!(updated.share_token, None);
    assert_eq!(updated.folder_id, Some(folder.id));
    assert_eq!(updated.size, 10);

    // Empty changeset is a safe no-op for an existing row and still errors for a missing row.
    let same = upload_repository::update(&context, upload.id, UploadChangeset::default()).await?;
    assert_eq!(same.name, updated.name);
    assert!(
        upload_repository::update(
            &context,
            Uuid::from_u128(999999),
            UploadChangeset::default()
        )
        .await
        .is_err()
    );

    // Folder rename normalizes NFD accents to NFC.
    let renamed = folder_repository::update(
        &context,
        folder.id,
        folder_repository::FolderChangeset {
            name: Some("Thu\u{031b} mu\u{0323}c".to_string()),
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(renamed.name, "Thư mục");

    Ok(())
}

#[tokio::test]
async fn upload_search_supports_any_null_not_null_and_value_filters() -> color_eyre::Result<()> {
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user_id = Uuid::now_v7();
    let folder = folder_repository::create(
        &context,
        folder_repository::NewFolder {
            user_id,
            parent_id: None,
            name: "Docs".to_string(),
        },
    )
    .await?;

    let root_file = upload_repository::create(
        &context,
        NewUpload {
            user_id,
            kind: "file".to_string(),
            object_key: "file/root.txt".to_string(),
            name: Some("root.txt".to_string()),
            share_token: Some("share-root".to_string()),
            content_type: "text/plain".to_string(),
            size: 1,
            status: "attached".to_string(),
            ..Default::default()
        },
    )
    .await?;
    let nested_file = upload_repository::create(
        &context,
        NewUpload {
            user_id,
            kind: "file".to_string(),
            object_key: "file/nested.txt".to_string(),
            folder_id: Some(folder.id),
            name: Some("nested.txt".to_string()),
            content_type: "text/plain".to_string(),
            size: 1,
            status: "attached".to_string(),
            ..Default::default()
        },
    )
    .await?;

    let filter = upload_repository::UploadFilter {
        user_id: Some(user_id),
        kind: Some("file"),
        statuses: Some(&["attached"]),
        ..Default::default()
    };
    let (_, total) = upload_repository::search(
        &context,
        &UploadSearchParams {
            filter,
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(total, 2);

    let (items, _) = upload_repository::search(
        &context,
        &UploadSearchParams {
            filter: upload_repository::UploadFilter {
                folder_id: FieldFilter::IsNull,
                ..filter
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![root_file.id]
    );

    let (items, _) = upload_repository::search(
        &context,
        &UploadSearchParams {
            filter: upload_repository::UploadFilter {
                folder_id: FieldFilter::IsNotNull,
                ..filter
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![nested_file.id]
    );

    let (items, _) = upload_repository::search(
        &context,
        &UploadSearchParams {
            filter: upload_repository::UploadFilter {
                folder_id: FieldFilter::Value(folder.id),
                share_token: FieldFilter::IsNull,
                ..filter
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![nested_file.id]
    );

    let (items, _) = upload_repository::search(
        &context,
        &UploadSearchParams {
            filter: upload_repository::UploadFilter {
                share_token: FieldFilter::IsNotNull,
                ..filter
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![root_file.id]
    );

    let (items, _) = upload_repository::search(
        &context,
        &UploadSearchParams {
            filter: upload_repository::UploadFilter {
                share_token: FieldFilter::Value("share-root"),
                ..filter
            },
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(
        items.iter().map(|u| u.id).collect::<Vec<_>>(),
        vec![root_file.id]
    );

    Ok(())
}

#[tokio::test]
async fn regression_move_files_uses_one_batch_write() -> color_eyre::Result<()> {
    use my_axum::{
        core::db::query_counter, dto::file_dto::FileMoveDTO, use_case::file::move_file_use_case,
    };
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user_id = Uuid::now_v7();
    let folder = folder_repository::create(
        &context,
        folder_repository::NewFolder {
            user_id,
            parent_id: None,
            name: "Docs".to_string(),
        },
    )
    .await?;
    let mut ids = vec![];
    for key in ["first", "second", "third"] {
        let file = upload_repository::create(
            &context,
            NewUpload {
                user_id,
                kind: "file".into(),
                object_key: key.into(),
                folder_id: Some(folder.id),
                status: "attached".into(),
                ..Default::default()
            },
        )
        .await?;
        ids.push(file.id);
    }
    let count = query_counter::scope(async {
        move_file_use_case::execute(
            &context,
            user_id,
            FileMoveDTO {
                file_ids: ids.clone(),
                folder_ids: vec![],
                target_id: None,
            },
        )
        .await
        .unwrap();
        query_counter::current()
    })
    .await;
    assert_eq!(count, 3); // Count files, load folders, then update all files.
    for id in ids {
        assert_eq!(
            upload_repository::find_by_id(&context, id)
                .await?
                .unwrap()
                .folder_id,
            None
        );
    }
    Ok(())
}

#[tokio::test]
async fn batch_updates_require_ids_and_respect_every_filter() -> color_eyre::Result<()> {
    use upload_repository::{UploadFilter, find_many, update_many};
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let owner = Uuid::now_v7();
    let mut ids = Vec::new();
    for (user_id, kind, status) in [
        (owner, "file", "attached"),
        (owner, "file", "pending"),
        (owner, "avatar", "attached"),
        (Uuid::now_v7(), "file", "attached"),
        (owner, "file", "attached"),
    ] {
        let upload = upload_repository::create(
            &context,
            NewUpload {
                user_id,
                kind: kind.into(),
                status: status.into(),
                object_key: format!("file/{}", ids.len()),
                ..Default::default()
            },
        )
        .await?;
        ids.push(upload.id);
    }
    let filter = UploadFilter {
        user_id: Some(owner),
        kind: Some("file"),
        statuses: Some(&["attached"]),
        ..Default::default()
    };
    let rename = || UploadChangeset::default().name(Some("updated".into()));
    assert!(update_many(&context, filter, rename()).await.is_err());
    let empty = UploadFilter {
        ids: Some(&[]),
        ..filter
    };
    assert!(find_many(&context, empty).await?.is_empty());
    update_many(&context, empty, rename()).await?;
    let selected = UploadFilter {
        ids: Some(&ids[..4]),
        ..filter
    };
    let matches = find_many(&context, selected).await?;
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].id, ids[0]);
    update_many(&context, selected, rename()).await?;
    let all = find_many(&context, UploadFilter::default()).await?;
    assert_eq!(all.len(), ids.len());
    for row in all {
        assert_eq!(row.name.as_deref(), (row.id == ids[0]).then_some("updated"));
    }
    Ok(())
}

#[tokio::test]
async fn moving_multiple_folders_uses_one_scoped_update() -> color_eyre::Result<()> {
    use folder_repository::{NewFolder, create};
    use my_axum::{
        core::db::query_counter, dto::file_dto::FileMoveDTO, use_case::file::move_file_use_case,
    };
    let app = TestApp::spawn_db_only().await;
    let context = Context::builder(app.begin_transaction().await).build();
    let user_id = Uuid::now_v7();
    let root = create(
        &context,
        NewFolder {
            user_id,
            parent_id: None,
            name: "root".into(),
        },
    )
    .await?;
    let mut ids = Vec::new();
    for name in ["a", "b", "c"] {
        ids.push(
            create(
                &context,
                NewFolder {
                    user_id,
                    parent_id: Some(root.id),
                    name: name.into(),
                },
            )
            .await?
            .id,
        );
    }
    query_counter::scope(async {
        move_file_use_case::execute(
            &context,
            user_id,
            FileMoveDTO {
                file_ids: vec![],
                folder_ids: ids[..2].to_vec(),
                target_id: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(query_counter::current(), 2);
    })
    .await;
    for (i, id) in ids.into_iter().enumerate() {
        let folder = folder_repository::find_by_id(&context, id).await?.unwrap();
        assert_eq!(folder.parent_id, (i == 2).then_some(root.id));
    }
    Ok(())
}

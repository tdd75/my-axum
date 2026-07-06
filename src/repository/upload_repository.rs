use crate::core::context::Context;
use crate::core::db::filter::{apply_nullable_eq, apply_nullable_with, escape_like};
use crate::core::db::{
    ordering::{SortOrder, apply_order_by},
    pagination::calculate_offset,
};
use crate::model::upload::Upload;
use crate::util::text::nfc;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::Executor;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct UploadFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub user_ids: Option<&'a [Uuid]>,
    pub kind: Option<&'a str>,
    pub status: Option<&'a str>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
    pub statuses: Option<&'a [&'a str]>,
    pub folder_ids: Option<&'a [Uuid]>,
    pub name: Option<Option<&'a str>>,
    pub object_key: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub size: Option<i64>,
    pub folder_id: Option<Option<Uuid>>,
    pub share_token: Option<Option<&'a str>>,
    pub thumbnail_key: Option<Option<&'a str>>,
    pub storyboard_key: Option<Option<&'a str>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UploadOrderByField {
    Name,
    Size,
    CreatedAt,
}

#[derive(Default)]
pub struct UploadSearchParams<'a> {
    pub filter: UploadFilter<'a>,
    pub extensions: &'a [&'a str],
    pub content_type_prefixes: Option<&'a [&'a str]>,
    pub order_by: &'a [(UploadOrderByField, SortOrder)],
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &UploadSearchParams<'_>,
) -> Result<(Vec<Upload>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[])
        || filter.folder_ids == Some(&[])
        || filter.user_ids == Some(&[])
        || filter.statuses == Some(&[])
    {
        return Ok((Vec::new(), 0));
    }

    let mut txn = context.txn();
    let fields = Upload::fields();
    let mut query = Query::<List<Upload>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(id) = filter.user_id {
        query = query.filter(fields.user_id().eq(id));
    }
    if let Some(ids) = filter.user_ids {
        query = query.filter(fields.user_id().in_list(ids.to_vec()));
    }
    if let Some(kind) = filter.kind {
        query = query.filter(fields.kind().eq(kind));
    }
    if let Some(value) = filter.status {
        query = query.filter(fields.status().eq(value));
    }
    if let Some(from) = filter.created_at_from {
        query = query.filter(fields.created_at().ge(from));
    }
    if let Some(to) = filter.created_at_to {
        query = query.filter(fields.created_at().le(to));
    }
    if let Some(statuses) = filter.statuses {
        query = query.filter(
            fields
                .status()
                .in_list(statuses.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
        );
    }
    if let Some(ids) = filter.folder_ids {
        query = query.filter(
            fields
                .folder_id()
                .in_list(ids.iter().copied().map(Some).collect::<Vec<_>>()),
        );
    }
    if let Some(value) = filter.object_key {
        query = query.filter(fields.object_key().eq(value));
    }
    if let Some(value) = filter.content_type {
        query = query.filter(
            fields
                .content_type()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.size {
        query = query.filter(fields.size().eq(value));
    }
    query = apply_nullable_eq(query, fields.folder_id(), filter.folder_id);
    query = apply_nullable_eq(query, fields.share_token(), filter.share_token);
    query = apply_nullable_eq(query, fields.thumbnail_key(), filter.thumbnail_key);
    query = apply_nullable_eq(query, fields.storyboard_key(), filter.storyboard_key);

    if let Some(prefixes) = params.content_type_prefixes {
        let matches = prefixes
            .iter()
            .map(|prefix| fields.content_type().starts_with(prefix.to_string()))
            .reduce(|any, next| any.or(next));
        if let Some(matches) = matches {
            query = query.filter(matches);
        }
    }
    // Postgres needs ILIKE to ignore case; SQLite's LIKE already does.
    let native_ilike = txn.capability().native_ilike;
    let name_like = |pattern: String| {
        if native_ilike {
            fields.name().ilike(pattern)
        } else {
            fields.name().like_with_escape(pattern, '\\')
        }
    };
    query = apply_nullable_with(query, fields.name(), filter.name, |_, value| {
        name_like(format!("%{}%", escape_like(&nfc(value))))
    });
    let any_extension = params
        .extensions
        .iter()
        .map(|extension| name_like(format!("%.{}", escape_like(&nfc(extension)))))
        .reduce(|any, next| any.or(next));
    if let Some(any_extension) = any_extension {
        query = query.filter(any_extension);
    }

    let total_count = if let Some(page_size) = params.page_size {
        let total = query.clone().count().exec(&mut txn).await? as usize;
        if total == 0 || page_size == 0 {
            return Ok((Vec::new(), total));
        }
        Some(total)
    } else {
        None
    };

    let mut query = apply_order_by(query, params.order_by, &[], |field, order| match field {
        UploadOrderByField::Name => order.apply(fields.name()),
        UploadOrderByField::Size => order.apply(fields.size()),
        UploadOrderByField::CreatedAt => order.apply(fields.id()),
    })
    .order_by(fields.id().desc());
    if let Some(page_size) = params.page_size {
        query = query.limit(page_size as usize);
        let offset = calculate_offset(params.page, page_size) as usize;
        if offset > 0 {
            query = query.offset(offset);
        }
    }
    let rows = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(rows.len());
    Ok((rows, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<Upload>> {
    Ok(Upload::filter(Upload::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_object_key(context: &Context, object_key: &str) -> Result<Option<Upload>> {
    Ok(Upload::filter(Upload::fields().object_key().eq(object_key))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_share_token(context: &Context, token: &str) -> Result<Option<Upload>> {
    Ok(
        Upload::filter(Upload::fields().share_token().eq(Some(token.to_string())))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Upload>> {
    Ok(Upload::filter(Upload::fields().user_id().eq(user_id))
        .order_by(Upload::fields().id().desc())
        .exec(&mut context.txn())
        .await?)
}

// ===== Create =====

#[derive(Default, Clone)]
pub struct NewUpload {
    pub user_id: Uuid,
    pub kind: String,
    pub object_key: String,
    pub folder_id: Option<Uuid>,
    pub name: Option<String>,
    pub thumbnail_key: Option<String>,
    pub storyboard_key: Option<String>,
    pub share_token: Option<String>,
    pub content_type: String,
    pub size: i64,
    pub status: String,
}

pub async fn create(context: &Context, new: NewUpload) -> Result<Upload> {
    let mut created = bulk_create(context, vec![new]).await?;
    created.pop().ok_or_else(|| eyre!("Upload not created"))
}

pub async fn bulk_create(context: &Context, items: Vec<NewUpload>) -> Result<Vec<Upload>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = Upload::create_many();
    for new in items {
        batch = batch.item(
            Upload::create()
                .user_id(new.user_id)
                .kind(new.kind)
                .object_key(new.object_key)
                .folder_id(new.folder_id)
                .name(new.name.as_deref().map(nfc))
                .thumbnail_key(new.thumbnail_key)
                .storyboard_key(new.storyboard_key)
                .share_token(new.share_token)
                .content_type(new.content_type)
                .size(new.size)
                .status(new.status)
                .created_at(now),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct UploadChangeset {
    pub kind: Option<String>,
    pub folder_id: Option<Option<Uuid>>,
    pub name: Option<Option<String>>,
    pub thumbnail_key: Option<Option<String>>,
    pub storyboard_key: Option<Option<String>>,
    pub share_token: Option<Option<String>>,
    pub content_type: Option<String>,
    pub size: Option<i64>,
    pub status: Option<String>,
}

pub async fn update(context: &Context, id: Uuid, changeset: UploadChangeset) -> Result<Upload> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("Upload not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: UploadChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<Upload>>::all().filter(Upload::fields().id().in_list(ids.to_vec()));
    let mut query = <Upload as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.kind {
        query = query.kind(value);
        changed = true;
    }
    if let Some(value) = changeset.folder_id {
        query = query.folder_id(value);
        changed = true;
    }
    if let Some(value) = changeset.name {
        query = query.name(value.as_deref().map(nfc));
        changed = true;
    }
    if let Some(value) = changeset.thumbnail_key {
        query = query.thumbnail_key(value);
        changed = true;
    }
    if let Some(value) = changeset.storyboard_key {
        query = query.storyboard_key(value);
        changed = true;
    }
    if let Some(value) = changeset.share_token {
        query = query.share_token(value);
        changed = true;
    }
    if let Some(value) = changeset.content_type {
        query = query.content_type(value);
        changed = true;
    }
    if let Some(value) = changeset.size {
        query = query.size(value);
        changed = true;
    }
    if let Some(value) = changeset.status {
        query = query.status(value);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: Upload) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<Upload>>::all()
        .filter(Upload::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_object_keys(context: &Context, object_keys: &[String]) -> Result<()> {
    if object_keys.is_empty() {
        return Ok(());
    }

    let mut txn = context.txn();
    Query::<List<Upload>>::all()
        .filter(Upload::fields().object_key().in_list(object_keys.to_vec()))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

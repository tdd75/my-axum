use crate::core::context::Context;
use crate::core::db::filter::{apply_nullable_eq, escape_like};
use crate::core::db::pagination::calculate_offset;
use crate::model::folder::Folder;
use crate::util::text::nfc;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct FolderFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub parent_id: Option<Option<Uuid>>,
    pub name: Option<&'a str>,
    pub share_token: Option<Option<&'a str>>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct FolderSearchParams<'a> {
    pub filter: FolderFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &FolderSearchParams<'_>,
) -> Result<(Vec<Folder>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = Folder::fields();
    let mut query = Query::<List<Folder>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.user_id {
        query = query.filter(fields.user_id().eq(value));
    }
    query = apply_nullable_eq(query, fields.parent_id(), filter.parent_id);
    if let Some(value) = filter.name {
        query = query.filter(
            fields
                .name()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    query = apply_nullable_eq(query, fields.share_token(), filter.share_token);
    if let Some(from) = filter.created_at_from {
        query = query.filter(fields.created_at().ge(from));
    }
    if let Some(to) = filter.created_at_to {
        query = query.filter(fields.created_at().le(to));
    }

    let mut txn = context.txn();
    let total_count = if let Some(page_size) = params.page_size {
        let total = query.clone().count().exec(&mut txn).await? as usize;
        if total == 0 || page_size == 0 {
            return Ok((Vec::new(), total));
        }
        Some(total)
    } else {
        None
    };

    let mut query = query.order_by(fields.name().asc());
    if let Some(size) = params.page_size {
        let offset = calculate_offset(params.page, size);
        query = query.limit(size as usize).offset(offset as usize);
    }
    let rows = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(rows.len());
    Ok((rows, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<Folder>> {
    Ok(Folder::filter(Folder::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Folder>> {
    Ok(Folder::filter(Folder::fields().user_id().eq(user_id))
        .order_by(Folder::fields().name().asc())
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_share_token(context: &Context, token: &str) -> Result<Option<Folder>> {
    Ok(
        Folder::filter(Folder::fields().share_token().eq(Some(token.to_string())))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

// ===== Create =====

pub struct NewFolder {
    pub user_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
}

pub async fn create(context: &Context, new: NewFolder) -> Result<Folder> {
    let mut created = bulk_create(context, vec![new]).await?;
    created.pop().ok_or_else(|| eyre!("Folder not created"))
}

pub async fn bulk_create(context: &Context, items: Vec<NewFolder>) -> Result<Vec<Folder>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = Folder::create_many();
    for new in items {
        batch = batch.item(
            Folder::create()
                .user_id(new.user_id)
                .parent_id(new.parent_id)
                .name(nfc(&new.name))
                .created_at(now),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct FolderChangeset {
    pub parent_id: Option<Option<Uuid>>,
    pub name: Option<String>,
    pub share_token: Option<Option<String>>,
}

pub async fn update(context: &Context, id: Uuid, changeset: FolderChangeset) -> Result<Folder> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("Folder not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: FolderChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<Folder>>::all().filter(Folder::fields().id().in_list(ids.to_vec()));
    let mut query = <Folder as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.parent_id {
        query = query.parent_id(value);
        changed = true;
    }
    if let Some(value) = changeset.name {
        query = query.name(nfc(&value));
        changed = true;
    }
    if let Some(value) = changeset.share_token {
        query = query.share_token(value);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: Folder) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<Folder>>::all()
        .filter(Folder::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

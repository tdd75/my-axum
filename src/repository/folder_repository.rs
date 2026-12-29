use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

use crate::core::context::Context;
use crate::model::folder::Folder;
use crate::util::text::nfc;

pub async fn create(
    context: &Context,
    user_id: Uuid,
    parent_id: Option<Uuid>,
    name: &str,
) -> Result<Folder> {
    let mut txn = context.txn();
    Ok(Folder::create()
        .user_id(user_id)
        .parent_id(parent_id)
        .name(nfc(name))
        .created_at(now_rfc3339())
        .exec(&mut txn)
        .await?)
}

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<Folder>> {
    let mut txn = context.txn();
    Ok(Folder::filter(Folder::fields().id().eq(id))
        .first()
        .exec(&mut txn)
        .await?)
}

/// Every folder of a user; folder trees are small enough to walk in memory.
pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Folder>> {
    let mut txn = context.txn();
    Ok(Query::<List<Folder>>::all()
        .filter(Folder::fields().user_id().eq(user_id))
        .order_by(Folder::fields().name().asc())
        .exec(&mut txn)
        .await?)
}

pub async fn find_by_share_token(context: &Context, token: &str) -> Result<Option<Folder>> {
    let mut txn = context.txn();
    Ok(Folder::filter(Folder::fields().share_token().eq(token))
        .first()
        .exec(&mut txn)
        .await?)
}

#[derive(Default)]
pub struct FolderChangeset {
    pub name: Option<String>,
    pub parent_id: Option<Option<Uuid>>,
    pub share_token: Option<Option<String>>,
}

pub async fn update(
    context: &Context,
    mut folder: Folder,
    changes: FolderChangeset,
) -> Result<Folder> {
    if changes.name.is_none() && changes.parent_id.is_none() && changes.share_token.is_none() {
        return Ok(folder);
    }
    let mut query = folder.update();
    if let Some(name) = changes.name {
        query = query.name(nfc(&name));
    }
    if let Some(parent) = changes.parent_id {
        query = query.parent_id(parent);
    }
    if let Some(token) = changes.share_token {
        query = query.share_token(token);
    }
    query.exec(&mut context.txn()).await?;
    Ok(folder)
}

pub async fn delete_by_ids(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut txn = context.txn();
    Query::<List<Folder>>::all()
        .filter(Folder::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

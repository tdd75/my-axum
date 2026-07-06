use crate::core::context::Context;
use crate::core::db::filter::escape_like;
use crate::core::db::pagination::calculate_offset;
use crate::model::drive_account::DriveAccount;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct DriveAccountFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub email: Option<&'a str>,
    pub refresh_token: Option<&'a str>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct DriveAccountSearchParams<'a> {
    pub filter: DriveAccountFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &DriveAccountSearchParams<'_>,
) -> Result<(Vec<DriveAccount>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = DriveAccount::fields();
    let mut query = Query::<List<DriveAccount>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.user_id {
        query = query.filter(fields.user_id().eq(value));
    }
    if let Some(value) = filter.email {
        query = query.filter(
            fields
                .email()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.refresh_token {
        query = query.filter(fields.refresh_token().eq(value));
    }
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

    let mut query = query.order_by(fields.id().desc());
    if let Some(size) = params.page_size {
        let offset = calculate_offset(params.page, size);
        query = query.limit(size as usize).offset(offset as usize);
    }
    let rows = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(rows.len());
    Ok((rows, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<DriveAccount>> {
    Ok(DriveAccount::filter(DriveAccount::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Option<DriveAccount>> {
    Ok(
        DriveAccount::filter(DriveAccount::fields().user_id().eq(user_id))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

// ===== Create =====

pub struct NewDriveAccount {
    pub user_id: Uuid,
    pub email: String,
    pub refresh_token: String,
}

pub async fn create(context: &Context, new: NewDriveAccount) -> Result<DriveAccount> {
    let mut created = bulk_create(context, vec![new]).await?;
    created
        .pop()
        .ok_or_else(|| eyre!("DriveAccount not created"))
}

pub async fn bulk_create(
    context: &Context,
    items: Vec<NewDriveAccount>,
) -> Result<Vec<DriveAccount>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = DriveAccount::create_many();
    for new in items {
        batch = batch.item(
            DriveAccount::create()
                .user_id(new.user_id)
                .email(new.email)
                .refresh_token(new.refresh_token)
                .created_at(now),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct DriveAccountChangeset {
    pub email: Option<String>,
    pub refresh_token: Option<String>,
}

pub async fn update(
    context: &Context,
    id: Uuid,
    changeset: DriveAccountChangeset,
) -> Result<DriveAccount> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("DriveAccount not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: DriveAccountChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<DriveAccount>>::all()
        .filter(DriveAccount::fields().id().in_list(ids.to_vec()));
    let mut query = <DriveAccount as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.email {
        query = query.email(value);
        changed = true;
    }
    if let Some(value) = changeset.refresh_token {
        query = query.refresh_token(value);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: DriveAccount) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<DriveAccount>>::all()
        .filter(DriveAccount::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<DriveAccount>>::all()
        .filter(DriveAccount::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

use crate::core::context::Context;
use crate::core::db::filter::escape_like;
use crate::core::db::pagination::calculate_offset;
use crate::model::auth::passkey::Passkey;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct PasskeyFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub user_handle: Option<Uuid>,
    pub credential_id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub credential: Option<&'a str>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
    pub last_used_at_from: Option<Timestamp>,
    pub last_used_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct PasskeySearchParams<'a> {
    pub filter: PasskeyFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &PasskeySearchParams<'_>,
) -> Result<(Vec<Passkey>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = Passkey::fields();
    let mut query = Query::<List<Passkey>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.user_id {
        query = query.filter(fields.user_id().eq(value));
    }
    if let Some(value) = filter.user_handle {
        query = query.filter(fields.user_handle().eq(value));
    }
    if let Some(value) = filter.credential_id {
        query = query.filter(fields.credential_id().eq(value));
    }
    if let Some(value) = filter.name {
        query = query.filter(
            fields
                .name()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.credential {
        query = query.filter(fields.credential().eq(value));
    }
    if let Some(from) = filter.created_at_from {
        query = query.filter(fields.created_at().ge(from));
    }
    if let Some(to) = filter.created_at_to {
        query = query.filter(fields.created_at().le(to));
    }
    if let Some(from) = filter.last_used_at_from {
        query = query.filter(fields.last_used_at().ge(from));
    }
    if let Some(to) = filter.last_used_at_to {
        query = query.filter(fields.last_used_at().le(to));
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

    let mut query = query.order_by(fields.id().asc());
    if let Some(size) = params.page_size {
        let offset = calculate_offset(params.page, size);
        query = query.limit(size as usize).offset(offset as usize);
    }
    let rows = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(rows.len());
    Ok((rows, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<Passkey>> {
    Ok(Passkey::filter(Passkey::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Passkey>> {
    Ok(Passkey::filter(Passkey::fields().user_id().eq(user_id))
        .order_by(Passkey::fields().id().asc())
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_credential_id(
    context: &Context,
    credential_id: &str,
) -> Result<Option<Passkey>> {
    Ok(
        Passkey::filter(Passkey::fields().credential_id().eq(credential_id))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

// ===== Create =====

pub struct NewPasskey {
    pub user_id: Uuid,
    pub user_handle: Uuid,
    pub credential_id: String,
    pub name: String,
    pub credential: String,
}

pub async fn create(context: &Context, new: NewPasskey) -> Result<Passkey> {
    let mut created = bulk_create(context, vec![new]).await?;
    created.pop().ok_or_else(|| eyre!("Passkey not created"))
}

pub async fn bulk_create(context: &Context, items: Vec<NewPasskey>) -> Result<Vec<Passkey>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = Passkey::create_many();
    for new in items {
        batch = batch.item(
            Passkey::create()
                .user_id(new.user_id)
                .user_handle(new.user_handle)
                .credential_id(new.credential_id)
                .name(new.name)
                .credential(new.credential)
                .created_at(now)
                .last_used_at(None),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct PasskeyChangeset {
    pub name: Option<String>,
    pub credential: Option<String>,
    pub last_used_at: Option<Option<Timestamp>>,
}

pub async fn update(context: &Context, id: Uuid, changeset: PasskeyChangeset) -> Result<Passkey> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("Passkey not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: PasskeyChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<Passkey>>::all().filter(Passkey::fields().id().in_list(ids.to_vec()));
    let mut query = <Passkey as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.name {
        query = query.name(value);
        changed = true;
    }
    if let Some(value) = changeset.credential {
        query = query.credential(value);
        changed = true;
    }
    if let Some(value) = changeset.last_used_at {
        query = query.last_used_at(value);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: Passkey) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<Passkey>>::all()
        .filter(Passkey::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<Passkey>>::all()
        .filter(Passkey::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

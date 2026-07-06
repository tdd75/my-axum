use crate::core::context::Context;
use crate::core::db::filter::apply_nullable_eq;
use crate::core::db::pagination::calculate_offset;
use crate::model::auth::passkey_challenge::PasskeyChallenge;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct PasskeyChallengeFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub token: Option<&'a str>,
    pub user_id: Option<Option<Uuid>>,
    pub state: Option<&'a str>,
    pub expires_at_from: Option<Timestamp>,
    pub expires_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct PasskeyChallengeSearchParams<'a> {
    pub filter: PasskeyChallengeFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &PasskeyChallengeSearchParams<'_>,
) -> Result<(Vec<PasskeyChallenge>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = PasskeyChallenge::fields();
    let mut query = Query::<List<PasskeyChallenge>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.token {
        query = query.filter(fields.token().eq(value));
    }
    query = apply_nullable_eq(query, fields.user_id(), filter.user_id);
    if let Some(value) = filter.state {
        query = query.filter(fields.state().eq(value));
    }
    if let Some(from) = filter.expires_at_from {
        query = query.filter(fields.expires_at().ge(from));
    }
    if let Some(to) = filter.expires_at_to {
        query = query.filter(fields.expires_at().le(to));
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

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<PasskeyChallenge>> {
    Ok(
        PasskeyChallenge::filter(PasskeyChallenge::fields().id().eq(id))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

pub async fn find_by_token(context: &Context, token: &str) -> Result<Option<PasskeyChallenge>> {
    Ok(
        PasskeyChallenge::filter(PasskeyChallenge::fields().token().eq(token))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

// ===== Create =====

pub struct NewPasskeyChallenge {
    pub token: String,
    pub user_id: Option<Uuid>,
    pub state: String,
    pub expires_at: Timestamp,
}

pub async fn create(context: &Context, new: NewPasskeyChallenge) -> Result<PasskeyChallenge> {
    let mut created = bulk_create(context, vec![new]).await?;
    created
        .pop()
        .ok_or_else(|| eyre!("PasskeyChallenge not created"))
}

pub async fn bulk_create(
    context: &Context,
    items: Vec<NewPasskeyChallenge>,
) -> Result<Vec<PasskeyChallenge>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let mut batch = PasskeyChallenge::create_many();
    for new in items {
        batch = batch.item(
            PasskeyChallenge::create()
                .token(new.token)
                .user_id(new.user_id)
                .state(new.state)
                .expires_at(new.expires_at),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct PasskeyChallengeChangeset {
    pub token: Option<String>,
    pub user_id: Option<Option<Uuid>>,
    pub state: Option<String>,
    pub expires_at: Option<Timestamp>,
}

pub async fn update(
    context: &Context,
    id: Uuid,
    changeset: PasskeyChallengeChangeset,
) -> Result<PasskeyChallenge> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("PasskeyChallenge not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: PasskeyChallengeChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<PasskeyChallenge>>::all()
        .filter(PasskeyChallenge::fields().id().in_list(ids.to_vec()));
    let mut query = <PasskeyChallenge as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.token {
        query = query.token(value);
        changed = true;
    }
    if let Some(value) = changeset.user_id {
        query = query.user_id(value);
        changed = true;
    }
    if let Some(value) = changeset.state {
        query = query.state(value);
        changed = true;
    }
    if let Some(value) = changeset.expires_at {
        query = query.expires_at(value);
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: PasskeyChallenge) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<PasskeyChallenge>>::all()
        .filter(PasskeyChallenge::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_expires_at_before(context: &Context, before: Timestamp) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<PasskeyChallenge>>::all()
        .filter(PasskeyChallenge::fields().expires_at().lt(before))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

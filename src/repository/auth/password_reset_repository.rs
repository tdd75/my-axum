use crate::core::context::Context;
use crate::core::db::pagination::calculate_offset;
use crate::model::auth::password_reset_token::PasswordResetToken;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct PasswordResetTokenFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub token: Option<&'a str>,
    pub retry_count: Option<i32>,
    pub expires_at_from: Option<Timestamp>,
    pub expires_at_to: Option<Timestamp>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct PasswordResetTokenSearchParams<'a> {
    pub filter: PasswordResetTokenFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &PasswordResetTokenSearchParams<'_>,
) -> Result<(Vec<PasswordResetToken>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = PasswordResetToken::fields();
    let mut query = Query::<List<PasswordResetToken>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.user_id {
        query = query.filter(fields.user_id().eq(value));
    }
    if let Some(value) = filter.token {
        query = query.filter(fields.token().eq(value));
    }
    if let Some(value) = filter.retry_count {
        query = query.filter(fields.retry_count().eq(value));
    }
    if let Some(from) = filter.expires_at_from {
        query = query.filter(fields.expires_at().ge(from));
    }
    if let Some(to) = filter.expires_at_to {
        query = query.filter(fields.expires_at().le(to));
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

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<PasswordResetToken>> {
    Ok(
        PasswordResetToken::filter(PasswordResetToken::fields().id().eq(id))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

pub async fn find_by_token(context: &Context, otp: &str) -> Result<Option<PasswordResetToken>> {
    Ok(
        PasswordResetToken::filter(PasswordResetToken::fields().token().eq(otp))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

pub async fn find_by_user_id(
    context: &Context,
    user_id: Uuid,
) -> Result<Option<PasswordResetToken>> {
    Ok(
        PasswordResetToken::filter(PasswordResetToken::fields().user_id().eq(user_id))
            .order_by(PasswordResetToken::fields().id().asc())
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

// ===== Create =====

pub struct NewPasswordResetToken {
    pub user_id: Uuid,
    pub token: String,
    pub expires_at: Timestamp,
}

pub async fn create(context: &Context, new: NewPasswordResetToken) -> Result<PasswordResetToken> {
    let mut created = bulk_create(context, vec![new]).await?;
    created
        .pop()
        .ok_or_else(|| eyre!("PasswordResetToken not created"))
}

pub async fn bulk_create(
    context: &Context,
    items: Vec<NewPasswordResetToken>,
) -> Result<Vec<PasswordResetToken>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = PasswordResetToken::create_many();
    for new in items {
        batch = batch.item(
            PasswordResetToken::create()
                .user_id(new.user_id)
                .token(new.token)
                .retry_count(0)
                .expires_at(new.expires_at)
                .created_at(Some(now)),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct PasswordResetTokenChangeset {
    pub token: Option<String>,
    pub retry_count: Option<i32>,
    pub expires_at: Option<Timestamp>,
}

pub async fn update(
    context: &Context,
    id: Uuid,
    changeset: PasswordResetTokenChangeset,
) -> Result<PasswordResetToken> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("PasswordResetToken not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: PasswordResetTokenChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<PasswordResetToken>>::all()
        .filter(PasswordResetToken::fields().id().in_list(ids.to_vec()));
    let mut query = <PasswordResetToken as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.token {
        query = query.token(value);
        changed = true;
    }
    if let Some(value) = changeset.retry_count {
        query = query.retry_count(value);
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

pub async fn delete(context: &Context, row: PasswordResetToken) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<PasswordResetToken>>::all()
        .filter(PasswordResetToken::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_expires_at_before(context: &Context, before: Timestamp) -> Result<()> {
    let mut txn = context.txn();

    Query::<List<PasswordResetToken>>::all()
        .filter(PasswordResetToken::fields().expires_at().lt(before))
        .delete()
        .exec(&mut txn)
        .await?;

    Ok(())
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<PasswordResetToken>>::all()
        .filter(PasswordResetToken::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;

    Ok(())
}

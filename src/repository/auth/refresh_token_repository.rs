use crate::core::context::Context;
use crate::core::db::filter::{apply_nullable_eq, apply_nullable_with, escape_like};
use crate::core::db::pagination::calculate_offset;
use crate::model::auth::refresh_token::RefreshToken;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct RefreshTokenFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub token: Option<&'a str>,
    pub session_id: Option<Option<Uuid>>,
    pub device_info: Option<Option<&'a str>>,
    pub ip_address: Option<Option<&'a str>>,
    pub expires_at_from: Option<Timestamp>,
    pub expires_at_to: Option<Timestamp>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct RefreshTokenSearchParams<'a> {
    pub filter: RefreshTokenFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &RefreshTokenSearchParams<'_>,
) -> Result<(Vec<RefreshToken>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = RefreshToken::fields();
    let mut query = Query::<List<RefreshToken>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.user_id {
        query = query.filter(fields.user_id().eq(value));
    }
    if let Some(value) = filter.token {
        query = query.filter(fields.token().eq(value));
    }
    query = apply_nullable_eq(query, fields.session_id(), filter.session_id);
    query = apply_nullable_with(
        query,
        fields.device_info(),
        filter.device_info,
        |f, value| f.like_with_escape(format!("%{}%", escape_like(value)), '\\'),
    );
    query = apply_nullable_eq(query, fields.ip_address(), filter.ip_address);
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

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<RefreshToken>> {
    Ok(RefreshToken::filter(RefreshToken::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_token(context: &Context, token: &str) -> Result<Option<RefreshToken>> {
    Ok(
        RefreshToken::filter(RefreshToken::fields().token().eq(token))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

// ===== Create =====

#[derive(Default, Clone)]
pub struct NewRefreshToken {
    pub user_id: Uuid,
    pub token: String,
    pub session_id: Option<Uuid>,
    pub device_info: Option<String>,
    pub ip_address: Option<String>,
    pub expires_at: Timestamp,
}

pub async fn create(context: &Context, new: NewRefreshToken) -> Result<RefreshToken> {
    let mut created = bulk_create(context, vec![new]).await?;
    created
        .pop()
        .ok_or_else(|| eyre!("RefreshToken not created"))
}

pub async fn bulk_create(
    context: &Context,
    items: Vec<NewRefreshToken>,
) -> Result<Vec<RefreshToken>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = RefreshToken::create_many();
    for new in items {
        batch = batch.item(
            RefreshToken::create()
                .user_id(new.user_id)
                .token(new.token)
                .session_id(new.session_id)
                .device_info(new.device_info)
                .ip_address(new.ip_address)
                .expires_at(new.expires_at)
                .created_at(Some(now)),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct RefreshTokenChangeset {
    pub token: Option<String>,
    pub session_id: Option<Option<Uuid>>,
    pub device_info: Option<Option<String>>,
    pub ip_address: Option<Option<String>>,
    pub expires_at: Option<Timestamp>,
}

pub async fn update(
    context: &Context,
    id: Uuid,
    changeset: RefreshTokenChangeset,
) -> Result<RefreshToken> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("RefreshToken not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: RefreshTokenChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<RefreshToken>>::all()
        .filter(RefreshToken::fields().id().in_list(ids.to_vec()));
    let mut query = <RefreshToken as toasty::schema::Model>::wrap_query(query).update();
    let mut changed = false;
    if let Some(value) = changeset.token {
        query = query.token(value);
        changed = true;
    }
    if let Some(value) = changeset.session_id {
        query = query.session_id(value);
        changed = true;
    }
    if let Some(value) = changeset.device_info {
        query = query.device_info(value);
        changed = true;
    }
    if let Some(value) = changeset.ip_address {
        query = query.ip_address(value);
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

pub async fn delete(context: &Context, row: RefreshToken) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<RefreshToken>>::all()
        .filter(RefreshToken::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_token(context: &Context, token: &str) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<RefreshToken>>::all()
        .filter(RefreshToken::fields().token().eq(token))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

pub async fn delete_by_tokens(context: &Context, token_strings: &[String]) -> Result<()> {
    let mut txn = context.txn();

    if token_strings.is_empty() {
        return Ok(());
    }

    Query::<List<RefreshToken>>::all()
        .filter(
            RefreshToken::fields()
                .token()
                .in_list(token_strings.to_vec()),
        )
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<RefreshToken>>::all()
        .filter(RefreshToken::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

pub async fn delete_by_session_ids(context: &Context, session_ids: &[Uuid]) -> Result<()> {
    if session_ids.is_empty() {
        return Ok(());
    }
    let mut txn = context.txn();
    Query::<List<RefreshToken>>::all()
        .filter(
            RefreshToken::fields()
                .session_id()
                .in_list(session_ids.to_vec()),
        )
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

use crate::util::time::now_rfc3339;
use color_eyre::Result;
use uuid::Uuid;

use crate::core::{context::Context, db::filter::FieldFilter, db::pagination::calculate_offset};
use crate::model::auth::refresh_token::RefreshToken;
use toasty::stmt::{List, Query};

#[derive(Debug, Clone, Default)]
pub struct NewRefreshToken {
    pub user_id: Uuid,
    pub token: String,
    pub session_id: Option<Uuid>,
    pub device_info: Option<String>,
    pub ip_address: Option<String>,
    pub expires_at: String,
}

#[derive(Default)]
pub struct RefreshTokenSearchParams<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub session_id: FieldFilter<Uuid>,
    pub token: Option<&'a str>,
    pub is_expired: Option<bool>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &RefreshTokenSearchParams<'_>,
) -> Result<(Vec<RefreshToken>, usize)> {
    let mut txn = context.txn();
    let now = now_rfc3339();
    let mut query = Query::<List<RefreshToken>>::all();
    if let Some(ids) = params.ids {
        query = if ids.is_empty() {
            query.filter(RefreshToken::fields().id().eq(Uuid::nil()))
        } else {
            query.filter(RefreshToken::fields().id().in_list(ids.to_vec()))
        };
    }
    if let Some(user_id) = params.user_id {
        query = query.filter(RefreshToken::fields().user_id().eq(user_id));
    }
    query = params
        .session_id
        .apply_eq(query, RefreshToken::fields().session_id());
    if let Some(token) = params.token {
        let pattern = format!("%{token}%");
        query = query.filter(RefreshToken::fields().token().like(pattern));
    }
    if let Some(is_expired) = params.is_expired {
        query = if is_expired {
            query.filter(RefreshToken::fields().expires_at().le(now.as_str()))
        } else {
            query.filter(RefreshToken::fields().expires_at().gt(now.as_str()))
        };
    }

    let total_count = query.clone().count().exec(&mut txn).await? as usize;

    if let Some(page_size) = params.page_size {
        let offset = calculate_offset(params.page, page_size) as usize;
        query = query.limit(page_size as usize);
        if offset > 0 {
            query = query.offset(offset);
        }
    }

    let tokens = query.exec(&mut txn).await?;

    Ok((tokens, total_count))
}

pub async fn find_by_token(context: &Context, token: &str) -> Result<Option<RefreshToken>> {
    let mut txn = context.txn();
    Ok(
        RefreshToken::filter(RefreshToken::fields().token().eq(token))
            .first()
            .exec(&mut txn)
            .await?,
    )
}

pub async fn find_by_user_and_token(
    context: &Context,
    user_id: Uuid,
    token: &str,
) -> Result<Option<RefreshToken>> {
    let mut txn = context.txn();
    let now = now_rfc3339();

    Ok(Query::<List<RefreshToken>>::all()
        .filter(RefreshToken::fields().user_id().eq(user_id))
        .filter(RefreshToken::fields().token().eq(token))
        .filter(RefreshToken::fields().expires_at().gt(now))
        .first()
        .exec(&mut txn)
        .await?)
}

pub async fn create(context: &Context, new: NewRefreshToken) -> Result<RefreshToken> {
    let mut txn = context.txn();
    Ok(RefreshToken::create()
        .user_id(new.user_id)
        .token(new.token)
        .session_id(new.session_id)
        .device_info(new.device_info)
        .ip_address(new.ip_address)
        .expires_at(new.expires_at)
        .created_at(Some(now_rfc3339()))
        .exec(&mut txn)
        .await?)
}

/// Moves the expiry earlier, never later.
pub async fn expire_by(context: &Context, mut token: RefreshToken, expires_at: &str) -> Result<()> {
    if token.expires_at.as_str() <= expires_at {
        return Ok(());
    }
    let mut txn = context.txn();
    token
        .update()
        .expires_at(expires_at.to_string())
        .exec(&mut txn)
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

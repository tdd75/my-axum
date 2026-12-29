use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

use crate::core::context::Context;
use crate::model::auth::user_session::UserSession;

pub struct NewUserSession {
    pub user_id: Uuid,
    pub device_info: Option<String>,
    pub ip_address: Option<String>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub expires_at: String,
}

pub async fn create(context: &Context, new: NewUserSession) -> Result<UserSession> {
    let mut txn = context.txn();
    let now = now_rfc3339();
    Ok(UserSession::create()
        .user_id(new.user_id)
        .device_info(new.device_info)
        .ip_address(new.ip_address)
        .city(new.city)
        .country(new.country)
        .created_at(now.clone())
        .last_active_at(now)
        .expires_at(new.expires_at)
        .exec(&mut txn)
        .await?)
}

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<UserSession>> {
    let mut txn = context.txn();
    Ok(UserSession::filter(UserSession::fields().id().eq(id))
        .first()
        .exec(&mut txn)
        .await?)
}

/// Sessions not yet expired, most recently active first.
pub async fn find_active_by_user(context: &Context, user_id: Uuid) -> Result<Vec<UserSession>> {
    let mut txn = context.txn();
    let now = now_rfc3339();
    let mut sessions = Query::<List<UserSession>>::all()
        .filter(UserSession::fields().user_id().eq(user_id))
        .filter(UserSession::fields().expires_at().gt(now))
        .exec(&mut txn)
        .await?;
    sessions.sort_by(|a, b| b.last_active_at.cmp(&a.last_active_at));
    Ok(sessions)
}

/// Records where and when the device was last seen, and how long the session now lasts.
pub async fn touch(
    context: &Context,
    mut session: UserSession,
    seen: NewUserSession,
) -> Result<()> {
    let mut txn = context.txn();
    let mut query = session
        .update()
        .last_active_at(now_rfc3339())
        .expires_at(seen.expires_at);
    if seen.device_info.is_some() {
        query = query.device_info(seen.device_info);
    }
    if seen.ip_address.is_some() {
        query = query.ip_address(seen.ip_address);
    }
    // A request without location keeps the last one known.
    if seen.country.is_some() {
        query = query.city(seen.city).country(seen.country);
    }
    query.exec(&mut txn).await?;
    Ok(())
}

pub async fn delete_by_ids(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut txn = context.txn();
    Query::<List<UserSession>>::all()
        .filter(UserSession::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<UserSession>>::all()
        .filter(UserSession::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

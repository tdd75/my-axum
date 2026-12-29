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

pub async fn find_many(
    context: &Context,
    user_id: Uuid,
    expires_after: &str,
) -> Result<Vec<UserSession>> {
    Ok(Query::<List<UserSession>>::all()
        .filter(UserSession::fields().user_id().eq(user_id))
        .filter(UserSession::fields().expires_at().gt(expires_after))
        .order_by(UserSession::fields().last_active_at().desc())
        .exec(&mut context.txn())
        .await?)
}

pub struct SessionChangeset {
    pub device_info: Option<String>,
    pub ip_address: Option<String>,
    pub city: Option<Option<String>>,
    pub country: Option<String>,
    pub last_active_at: String,
    pub expires_at: String,
}

pub async fn update(
    context: &Context,
    mut session: UserSession,
    changes: SessionChangeset,
) -> Result<()> {
    let mut query = session
        .update()
        .last_active_at(changes.last_active_at)
        .expires_at(changes.expires_at);
    if let Some(value) = changes.device_info {
        query = query.device_info(Some(value));
    }
    if let Some(value) = changes.ip_address {
        query = query.ip_address(Some(value));
    }
    if let Some(value) = changes.city {
        query = query.city(value);
    }
    if let Some(value) = changes.country {
        query = query.country(Some(value));
    }
    query.exec(&mut context.txn()).await?;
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

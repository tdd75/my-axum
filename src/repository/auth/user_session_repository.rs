use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::model::auth::user_session::UserSession;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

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

#[derive(Default, Clone, Copy)]
pub struct UserSessionFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub device_info: FieldFilter<&'a str>,
    pub ip_address: FieldFilter<&'a str>,
    pub city: FieldFilter<&'a str>,
    pub country: FieldFilter<&'a str>,
    pub created_at: Option<&'a str>,
    pub last_active_at: Option<&'a str>,
    pub expires_at: Option<&'a str>,
    pub expires_after: Option<&'a str>,
    pub expires_at_or_before: Option<&'a str>,
    pub expires_before: Option<&'a str>,
}

impl UserSessionFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<UserSession>> {
        let fields = UserSession::fields();
        let mut query = Query::<List<UserSession>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        query = self.device_info.apply_eq(query, fields.device_info());
        query = self.ip_address.apply_eq(query, fields.ip_address());
        query = self.city.apply_eq(query, fields.city());
        query = self.country.apply_eq(query, fields.country());
        if let Some(value) = self.created_at {
            query = query.filter(fields.created_at().eq(value));
        }
        if let Some(value) = self.last_active_at {
            query = query.filter(fields.last_active_at().eq(value));
        }
        if let Some(value) = self.expires_at {
            query = query.filter(fields.expires_at().eq(value));
        }
        if let Some(value) = self.expires_after {
            query = query.filter(fields.expires_at().gt(value));
        }
        if let Some(value) = self.expires_at_or_before {
            query = query.filter(fields.expires_at().le(value));
        }
        if let Some(value) = self.expires_before {
            query = query.filter(fields.expires_at().lt(value));
        }
        query
    }
}

changeset!(UserSessionChangeset {
    device_info: Option<String>,
    ip_address: Option<String>,
    city: Option<String>,
    country: Option<String>,
    last_active_at: String,
    expires_at: String,
});

repository_crud!(
    UserSession,
    UserSessionFilter,
    UserSessionChangeset,
    last_active_at.desc
);
paged_search!(UserSession, UserSessionFilter, UserSessionSearchParams);

async fn write_changes(
    context: &Context,
    filter: UserSessionFilter<'_>,
    changes: UserSessionChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <UserSession as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.device_info {
        query = query.device_info(value);
    }
    if let Some(value) = changes.ip_address {
        query = query.ip_address(value);
    }
    if let Some(value) = changes.city {
        query = query.city(value);
    }
    if let Some(value) = changes.country {
        query = query.country(value);
    }
    if let Some(value) = changes.last_active_at {
        query = query.last_active_at(value);
    }
    if let Some(value) = changes.expires_at {
        query = query.expires_at(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn delete_by_ids(context: &Context, ids: &[Uuid]) -> Result<()> {
    delete_many(
        context,
        UserSessionFilter {
            ids: Some(ids),
            ..Default::default()
        },
    )
    .await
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

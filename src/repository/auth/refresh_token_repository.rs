use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::model::auth::refresh_token::RefreshToken;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

#[derive(Default, Clone)]
pub struct NewRefreshToken {
    pub user_id: Uuid,
    pub token: String,
    pub session_id: Option<Uuid>,
    pub device_info: Option<String>,
    pub ip_address: Option<String>,
    pub expires_at: String,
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

#[derive(Default, Clone, Copy)]
pub struct RefreshTokenFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub token: Option<&'a str>,
    pub session_id: FieldFilter<Uuid>,
    pub device_info: FieldFilter<&'a str>,
    pub ip_address: FieldFilter<&'a str>,
    pub expires_at: Option<&'a str>,
    pub created_at: FieldFilter<&'a str>,
    pub expires_after: Option<&'a str>,
    pub expires_at_or_before: Option<&'a str>,
    pub expires_before: Option<&'a str>,
}

impl RefreshTokenFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<RefreshToken>> {
        let fields = RefreshToken::fields();
        let mut query = Query::<List<RefreshToken>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        if let Some(value) = self.token {
            query = query.filter(fields.token().eq(value));
        }
        query = self.session_id.apply_eq(query, fields.session_id());
        query = self.device_info.apply_eq(query, fields.device_info());
        query = self.ip_address.apply_eq(query, fields.ip_address());
        if let Some(value) = self.expires_at {
            query = query.filter(fields.expires_at().eq(value));
        }
        query = self.created_at.apply_eq(query, fields.created_at());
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

changeset!(RefreshTokenChangeset {
    token: String,
    session_id: Option<Uuid>,
    device_info: Option<String>,
    ip_address: Option<String>,
    expires_at: String,
});

repository_crud!(
    RefreshToken,
    RefreshTokenFilter,
    RefreshTokenChangeset,
    id.desc
);

async fn write_changes(
    context: &Context,
    filter: RefreshTokenFilter<'_>,
    changes: RefreshTokenChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <RefreshToken as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.token {
        query = query.token(value);
    }
    if let Some(value) = changes.session_id {
        query = query.session_id(value);
    }
    if let Some(value) = changes.device_info {
        query = query.device_info(value);
    }
    if let Some(value) = changes.ip_address {
        query = query.ip_address(value);
    }
    if let Some(value) = changes.expires_at {
        query = query.expires_at(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

#[derive(Default)]
pub struct RefreshTokenSearchParams<'a> {
    pub filter: RefreshTokenFilter<'a>,
    pub token_contains: Option<&'a str>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}
pub async fn search(
    context: &Context,
    params: &RefreshTokenSearchParams<'_>,
) -> Result<(Vec<RefreshToken>, usize)> {
    if params.filter.matches_nothing() {
        return Ok((vec![], 0));
    }
    let mut txn = context.txn();
    let mut query = params.filter.query();
    if let Some(token) = params.token_contains {
        query = query.filter(RefreshToken::fields().token().like(format!("%{token}%")));
    }
    let total = query.clone().count().exec(&mut txn).await? as usize;
    query = query.order_by(RefreshToken::fields().id().desc());
    if let Some(size) = params.page_size {
        query = query
            .limit(size as usize)
            .offset(crate::core::db::pagination::calculate_offset(params.page, size) as usize);
    }
    Ok((query.exec(&mut txn).await?, total))
}

pub async fn find_by_token(context: &Context, token: &str) -> Result<Option<RefreshToken>> {
    find_one(
        context,
        RefreshTokenFilter {
            token: Some(token),
            ..Default::default()
        },
    )
    .await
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

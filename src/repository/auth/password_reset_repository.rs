use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::model::auth::password_reset_token::PasswordResetToken;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewPasswordResetToken {
    pub user_id: Uuid,
    pub token: String,
    pub expires_at: String,
}

pub async fn create(context: &Context, new: NewPasswordResetToken) -> Result<PasswordResetToken> {
    let mut txn = context.txn();
    Ok(PasswordResetToken::create()
        .user_id(new.user_id)
        .token(new.token)
        .retry_count(0)
        .expires_at(new.expires_at)
        .created_at(Some(now_rfc3339()))
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct PasswordResetTokenFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub token: Option<&'a str>,
    pub retry_count: Option<i32>,
    pub expires_at: Option<&'a str>,
    pub created_at: FieldFilter<&'a str>,
    pub expires_after: Option<&'a str>,
    pub expires_at_or_before: Option<&'a str>,
    pub expires_before: Option<&'a str>,
}

impl PasswordResetTokenFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<PasswordResetToken>> {
        let fields = PasswordResetToken::fields();
        let mut query = Query::<List<PasswordResetToken>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        if let Some(value) = self.token {
            query = query.filter(fields.token().eq(value));
        }
        if let Some(value) = self.retry_count {
            query = query.filter(fields.retry_count().eq(value));
        }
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

changeset!(PasswordResetTokenChangeset {
    token: String,
    retry_count: i32,
    expires_at: String,
});

repository_crud!(
    PasswordResetToken,
    PasswordResetTokenFilter,
    PasswordResetTokenChangeset,
    id.asc
);
paged_search!(
    PasswordResetToken,
    PasswordResetTokenFilter,
    PasswordResetTokenSearchParams
);

async fn write_changes(
    context: &Context,
    filter: PasswordResetTokenFilter<'_>,
    changes: PasswordResetTokenChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query =
        <PasswordResetToken as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.token {
        query = query.token(value);
    }
    if let Some(value) = changes.retry_count {
        query = query.retry_count(value);
    }
    if let Some(value) = changes.expires_at {
        query = query.expires_at(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn find_by_token(context: &Context, otp: &str) -> Result<Option<PasswordResetToken>> {
    find_one(
        context,
        PasswordResetTokenFilter {
            token: Some(otp),
            ..Default::default()
        },
    )
    .await
}

pub async fn find_by_user_id(
    context: &Context,
    user_id: Uuid,
) -> Result<Option<PasswordResetToken>> {
    find_one(
        context,
        PasswordResetTokenFilter {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_expires_at_before(context: &Context, before: &str) -> Result<()> {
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

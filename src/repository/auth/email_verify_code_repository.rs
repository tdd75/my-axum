use crate::core::context::Context;
use crate::model::auth::email_verify_code::EmailVerifyCode;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewEmailVerifyCode {
    pub user_id: Uuid,
    pub code: String,
    pub expires_at: String,
}

pub async fn create(context: &Context, new: NewEmailVerifyCode) -> Result<EmailVerifyCode> {
    let mut txn = context.txn();
    Ok(EmailVerifyCode::create()
        .user_id(new.user_id)
        .code(new.code)
        .retry_count(0)
        .expires_at(new.expires_at)
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct EmailVerifyCodeFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub code: Option<&'a str>,
    pub retry_count: Option<i32>,
    pub expires_at: Option<&'a str>,
    pub expires_after: Option<&'a str>,
    pub expires_at_or_before: Option<&'a str>,
    pub expires_before: Option<&'a str>,
}

impl EmailVerifyCodeFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<EmailVerifyCode>> {
        let fields = EmailVerifyCode::fields();
        let mut query = Query::<List<EmailVerifyCode>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        if let Some(value) = self.code {
            query = query.filter(fields.code().eq(value));
        }
        if let Some(value) = self.retry_count {
            query = query.filter(fields.retry_count().eq(value));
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

changeset!(EmailVerifyCodeChangeset {
    code: String,
    retry_count: i32,
    expires_at: String,
});

repository_crud!(
    EmailVerifyCode,
    EmailVerifyCodeFilter,
    EmailVerifyCodeChangeset,
    id.desc
);
paged_search!(
    EmailVerifyCode,
    EmailVerifyCodeFilter,
    EmailVerifyCodeSearchParams
);

async fn write_changes(
    context: &Context,
    filter: EmailVerifyCodeFilter<'_>,
    changes: EmailVerifyCodeChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <EmailVerifyCode as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.code {
        query = query.code(value);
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

pub async fn find_by_user_id(context: &Context, user_id: Uuid) -> Result<Option<EmailVerifyCode>> {
    find_one(
        context,
        EmailVerifyCodeFilter {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<EmailVerifyCode>>::all()
        .filter(EmailVerifyCode::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

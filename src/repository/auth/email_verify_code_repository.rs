use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

use crate::core::context::Context;
use crate::model::auth::email_verify_code::EmailVerifyCode;

pub async fn find_by_user_id(context: &Context, user_id: Uuid) -> Result<Option<EmailVerifyCode>> {
    let mut txn = context.txn();
    Ok(
        EmailVerifyCode::filter(EmailVerifyCode::fields().user_id().eq(user_id))
            .first()
            .exec(&mut txn)
            .await?,
    )
}

pub async fn create(
    context: &Context,
    user_id: Uuid,
    code: String,
    expires_at: String,
) -> Result<EmailVerifyCode> {
    let mut txn = context.txn();
    Ok(EmailVerifyCode::create()
        .user_id(user_id)
        .code(code)
        .retry_count(0)
        .expires_at(expires_at)
        .exec(&mut txn)
        .await?)
}

pub async fn update_retry_count(
    context: &Context,
    mut code: EmailVerifyCode,
    retry_count: i32,
) -> Result<()> {
    let mut txn = context.txn();
    code.update()
        .retry_count(retry_count)
        .exec(&mut txn)
        .await?;
    Ok(())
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

use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

use crate::core::context::Context;
use crate::model::auth::password_reset_token::PasswordResetToken;

pub async fn find_by_token(context: &Context, otp: &str) -> Result<Option<PasswordResetToken>> {
    let mut txn = context.txn();
    Ok(
        PasswordResetToken::filter(PasswordResetToken::fields().token().eq(otp))
            .first()
            .exec(&mut txn)
            .await?,
    )
}

pub async fn find_by_user_id(
    context: &Context,
    user_id: Uuid,
) -> Result<Option<PasswordResetToken>> {
    let mut txn = context.txn();
    Ok(
        PasswordResetToken::filter(PasswordResetToken::fields().user_id().eq(user_id))
            .first()
            .exec(&mut txn)
            .await?,
    )
}

pub async fn create(
    context: &Context,
    user_id: Uuid,
    token: String,
    expires_at: String,
) -> Result<PasswordResetToken> {
    let mut txn = context.txn();
    Ok(PasswordResetToken::create()
        .user_id(user_id)
        .token(token)
        .retry_count(0)
        .expires_at(expires_at)
        .created_at(Some(now_rfc3339()))
        .exec(&mut txn)
        .await?)
}

pub async fn update_retry_count(
    context: &Context,
    mut reset_token: PasswordResetToken,
    retry_count: i32,
) -> Result<PasswordResetToken> {
    let mut txn = context.txn();
    reset_token
        .update()
        .retry_count(retry_count)
        .exec(&mut txn)
        .await?;
    Ok(reset_token)
}

pub async fn delete(context: &Context, reset_token: PasswordResetToken) -> Result<()> {
    let mut txn = context.txn();
    reset_token.delete().exec(&mut txn).await?;
    Ok(())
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

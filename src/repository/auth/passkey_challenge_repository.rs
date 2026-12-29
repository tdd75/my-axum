use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

use crate::core::context::Context;
use crate::model::auth::passkey_challenge::PasskeyChallenge;

pub async fn create(
    context: &Context,
    token: String,
    user_id: Option<Uuid>,
    state: String,
    expires_at: String,
) -> Result<PasskeyChallenge> {
    let mut txn = context.txn();
    Ok(PasskeyChallenge::create()
        .token(token)
        .user_id(user_id)
        .state(state)
        .expires_at(expires_at)
        .exec(&mut txn)
        .await?)
}

pub async fn find_by_token(context: &Context, token: &str) -> Result<Option<PasskeyChallenge>> {
    Ok(
        PasskeyChallenge::filter(PasskeyChallenge::fields().token().eq(token))
            .first()
            .exec(&mut context.txn())
            .await?,
    )
}

pub async fn delete(context: &Context, challenge: PasskeyChallenge) -> Result<()> {
    challenge.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn delete_by_expires_at_before(context: &Context, before: &str) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<PasskeyChallenge>>::all()
        .filter(PasskeyChallenge::fields().expires_at().lt(before))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

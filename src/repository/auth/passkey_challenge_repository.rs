use crate::util::time::now_rfc3339;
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

/// Removes and returns an unexpired challenge, so each one is usable once.
pub async fn take(context: &Context, token: &str) -> Result<Option<PasskeyChallenge>> {
    let mut txn = context.txn();
    let Some(challenge) = PasskeyChallenge::filter(PasskeyChallenge::fields().token().eq(token))
        .first()
        .exec(&mut txn)
        .await?
    else {
        return Ok(None);
    };
    let expired = challenge.expires_at < now_rfc3339();
    challenge.clone().delete().exec(&mut txn).await?;
    Ok((!expired).then_some(challenge))
}

pub async fn delete_expired(context: &Context) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<PasskeyChallenge>>::all()
        .filter(PasskeyChallenge::fields().expires_at().lt(now_rfc3339()))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

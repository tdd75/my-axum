use crate::util::time::format_rfc3339;
use crate::util::time::now_rfc3339;
use axum::http::StatusCode;
use rust_i18n::t;
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;
use webauthn_rs::Webauthn;

use crate::{
    config::setting::Setting,
    core::{context::Context, dto::error_dto::ErrorDTO},
    repository::{auth::passkey_challenge_repository, auth::passkey_repository},
    util::auth::webauthn,
};

pub const CHALLENGE_EXPIRES_MINUTES: i64 = 5;

pub fn relying_party() -> Result<Webauthn, ErrorDTO> {
    webauthn::relying_party(&Setting::new().app_url).map_err(ErrorDTO::map_internal_error)
}

/// The handle the user's passkeys already carry, else the user id.
pub async fn user_handle(context: &Context, user_id: Uuid) -> Result<Uuid, ErrorDTO> {
    Ok(passkey_repository::find_by_user(context, user_id)
        .await
        .map_err(ErrorDTO::map_internal_error)?
        .first()
        .map_or(user_id, |passkey| passkey.user_handle))
}

pub fn invalid(context: &Context) -> ErrorDTO {
    ErrorDTO::new(
        StatusCode::BAD_REQUEST,
        t!("passkey.invalid", locale = &context.locale).to_string(),
    )
}

/// Stores ceremony state and returns the token the client sends back with its answer.
pub async fn save_challenge<T: Serialize>(
    context: &Context,
    user_id: Option<Uuid>,
    state: &T,
) -> Result<String, ErrorDTO> {
    let token = uuid::Uuid::new_v4().to_string();
    let expires_at =
        jiff::Timestamp::now() + jiff::SignedDuration::from_mins(CHALLENGE_EXPIRES_MINUTES);
    passkey_challenge_repository::create(
        context,
        passkey_challenge_repository::NewPasskeyChallenge {
            token: token.clone(),
            user_id,
            state: serde_json::to_string(state).map_err(ErrorDTO::map_internal_error)?,
            expires_at: format_rfc3339(expires_at),
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    Ok(token)
}

/// Consumes the ceremony state for `token`, returning its user and state.
pub async fn take_challenge<T: DeserializeOwned>(
    context: &Context,
    token: &str,
) -> Result<(Option<Uuid>, T), ErrorDTO> {
    let challenge = passkey_challenge_repository::find_by_token(context, token)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    let expired = || {
        ErrorDTO::new(
            StatusCode::BAD_REQUEST,
            t!("passkey.expired", locale = &context.locale).to_string(),
        )
    };
    let mut challenge = challenge.ok_or_else(expired)?;
    let is_expired = challenge.expires_at < now_rfc3339();
    let user_id = challenge.user_id;
    let state = std::mem::take(&mut challenge.state);
    passkey_challenge_repository::delete(context, challenge)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    if is_expired {
        return Err(expired());
    }
    let state = serde_json::from_str(&state).map_err(ErrorDTO::map_internal_error)?;
    Ok((user_id, state))
}

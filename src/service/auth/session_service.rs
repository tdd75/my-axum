use crate::util::time::strictly_after;
use axum::http::{HeaderMap, StatusCode};
use jiff::{SignedDuration, Timestamp};
use rust_i18n::t;
use uuid::Uuid;

use crate::{
    config::setting::Setting,
    core::{context::Context, dto::error_dto::ErrorDTO},
    model::{auth::refresh_token::RefreshToken, user::User},
    repository::{
        auth::{
            password_reset_repository,
            refresh_token_repository::{self, NewRefreshToken},
            user_session_repository::{self, NewUserSession},
        },
        user_repository,
    },
    service::auth::{
        client_service::{get_client_ip, get_client_location, get_device_info},
        cookie_service::set_auth_cookies,
    },
    util::auth::jwt::{ACCESS_TOKEN, REFRESH_TOKEN, decode_token, encode_session_token},
};

/// `remember` off marks the refresh token so every rotation keeps session-only cookies.
pub async fn generate_token_pair(
    user_id: Uuid,
    remember: bool,
) -> Result<(String, String), ErrorDTO> {
    generate_session_tokens(user_id, None, remember)
}

/// Tokens that carry their sign-in, so signing the device out ends them at once.
pub fn generate_session_tokens(
    user_id: Uuid,
    session_id: Option<Uuid>,
    remember: bool,
) -> Result<(String, String), ErrorDTO> {
    let setting = Setting::get();

    let access_token = encode_session_token(
        user_id,
        ACCESS_TOKEN,
        SignedDuration::from_secs(setting.jwt_access_token_expires),
        &setting.jwt_secret,
        false,
        session_id,
    )
    .map_err(ErrorDTO::map_internal_error)?;

    let refresh_token = encode_session_token(
        user_id,
        REFRESH_TOKEN,
        SignedDuration::from_secs(setting.jwt_refresh_token_expires),
        &setting.jwt_secret,
        !remember,
        session_id,
    )
    .map_err(ErrorDTO::map_internal_error)?;

    Ok((access_token, refresh_token))
}

/// The signed-in user the auth layer attached to the request.
pub fn require_user(context: &Context) -> Result<&User, ErrorDTO> {
    context.user.as_ref().ok_or_else(|| {
        ErrorDTO::new(
            StatusCode::UNAUTHORIZED,
            t!("auth.user_not_authenticated", locale = &context.locale).to_string(),
        )
    })
}

/// Issues a token pair, records the refresh token and returns the auth cookies.
pub async fn start_session(
    context: &Context,
    user_id: Uuid,
    headers: &HeaderMap,
) -> Result<HeaderMap, ErrorDTO> {
    let (access, refresh) = open_session(context, user_id, true, headers).await?;
    let mut cookies = HeaderMap::new();
    set_auth_cookies(&mut cookies, &access, &refresh, true);
    Ok(cookies)
}

/// Signs a new device in: records the session and issues its first token pair.
pub async fn open_session(
    context: &Context,
    user_id: Uuid,
    remember: bool,
    headers: &HeaderMap,
) -> Result<(String, String), ErrorDTO> {
    let session = user_session_repository::create(context, seen_session(user_id, headers))
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    let (access, refresh) = generate_session_tokens(user_id, Some(session.id), remember)?;
    store_refresh_token(context, user_id, Some(session.id), &refresh, headers).await?;
    Ok((access, refresh))
}

/// Rotates the tokens of a sign-in and notes the device as just seen; tokens issued before
/// sessions existed get a session of their own.
pub async fn continue_session(
    context: &Context,
    user_id: Uuid,
    session_id: Option<Uuid>,
    remember: bool,
    headers: &HeaderMap,
) -> Result<(String, String), ErrorDTO> {
    let stored = match session_id {
        Some(id) => user_session_repository::find_by_id(context, id)
            .await
            .map_err(ErrorDTO::map_internal_error)?,
        None => None,
    };
    let Some(session) = stored else {
        return open_session(context, user_id, remember, headers).await;
    };
    let id = session.id;
    let seen = seen_session(user_id, headers);
    let changeset = user_session_repository::UserSessionChangeset {
        device_info: seen.device_info.map(Some),
        ip_address: seen.ip_address.map(Some),
        // Preserve the previous city when the request has no location.
        city: seen.country.is_some().then_some(seen.city),
        country: seen.country.map(Some),
        last_active_at: Some(Timestamp::now()),
        expires_at: Some(seen.expires_at),
    };
    user_session_repository::bulk_update(context, &[id], changeset)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    let (access, refresh) = generate_session_tokens(user_id, Some(id), remember)?;
    store_refresh_token(context, user_id, Some(id), &refresh, headers).await?;
    Ok((access, refresh))
}

/// Signs devices out: their sessions and refresh tokens go.
pub async fn end_sessions(context: &Context, session_ids: &[Uuid]) -> Result<(), ErrorDTO> {
    refresh_token_repository::delete_by_session_ids(context, session_ids)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    user_session_repository::bulk_delete(context, session_ids)
        .await
        .map_err(ErrorDTO::map_internal_error)
}

fn seen_session(user_id: Uuid, headers: &HeaderMap) -> NewUserSession {
    let setting = Setting::get();
    let (city, country) = get_client_location(headers);
    NewUserSession {
        user_id,
        device_info: get_device_info(headers),
        ip_address: get_client_ip(headers),
        city,
        country,
        expires_at: Timestamp::now() + SignedDuration::from_secs(setting.jwt_refresh_token_expires),
    }
}

pub async fn create_refresh_token_record(
    context: &Context,
    user_id: Uuid,
    token: &str,
    headers: &HeaderMap,
) -> Result<RefreshToken, ErrorDTO> {
    store_refresh_token(context, user_id, None, token, headers).await
}

async fn store_refresh_token(
    context: &Context,
    user_id: Uuid,
    session_id: Option<Uuid>,
    token: &str,
    headers: &HeaderMap,
) -> Result<RefreshToken, ErrorDTO> {
    let setting = Setting::get();
    let device_info = get_device_info(headers);
    let ip_address = get_client_ip(headers);
    let expires_at =
        Timestamp::now() + SignedDuration::from_secs(setting.jwt_refresh_token_expires);

    let refresh_token_record = NewRefreshToken {
        user_id,
        token: token.to_string(),
        session_id,
        device_info,
        ip_address,
        expires_at,
    };

    refresh_token_repository::create(context, refresh_token_record)
        .await
        .map_err(ErrorDTO::map_internal_error)
}

/// Ends every session and pending reset code, e.g. after the password changes hands.
pub async fn revoke_sessions(context: &Context, user_id: Uuid) -> Result<(), ErrorDTO> {
    refresh_token_repository::delete_by_user_id(context, user_id)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    user_session_repository::delete_by_user_id(context, user_id)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    password_reset_repository::delete_by_user_id(context, user_id)
        .await
        .map_err(ErrorDTO::map_internal_error)
}

/// Locked accounts can neither sign in nor keep a session.
pub fn ensure_active(user: &User, status: StatusCode, locale: &str) -> Result<(), ErrorDTO> {
    if user.disabled_at.is_some() {
        return Err(ErrorDTO::new(
            status,
            t!("auth.account_disabled", locale = locale).to_string(),
        ));
    }
    Ok(())
}

pub async fn get_current_user(context: &Context, access_token: &str) -> Result<User, ErrorDTO> {
    authenticate(context, access_token)
        .await
        .map(|(user, _)| user)
}

/// The user an access token belongs to, and its sign-in when the token carries one.
pub async fn authenticate(
    context: &Context,
    access_token: &str,
) -> Result<(User, Option<Uuid>), ErrorDTO> {
    let setting = Setting::get();

    let claims =
        decode_token(access_token, ACCESS_TOKEN, setting.jwt_secret.as_str()).map_err(|_| {
            ErrorDTO::new(
                StatusCode::UNAUTHORIZED,
                t!("authorization.invalid_token", locale = &context.locale).to_string(),
            )
        })?;

    let user = user_repository::find_by_id(context, claims.sub)
        .await
        .map_err(ErrorDTO::map_internal_error)?
        .ok_or_else(|| {
            ErrorDTO::new(
                StatusCode::UNAUTHORIZED,
                t!("authorization.user_not_found", locale = &context.locale).to_string(),
            )
        })?;
    if user.email_verified_at.is_none() {
        return Err(ErrorDTO::new(
            StatusCode::UNAUTHORIZED,
            t!("authorization.email_unverified", locale = &context.locale).to_string(),
        ));
    }
    ensure_active(&user, StatusCode::UNAUTHORIZED, &context.locale)?;

    if let Some(sid) = claims.sid {
        let now = Timestamp::now();
        let live = user_session_repository::find_by_id(context, sid)
            .await
            .map_err(ErrorDTO::map_internal_error)?
            .is_some_and(|session| session.user_id == user.id && session.expires_at > now);
        if !live {
            return Err(ErrorDTO::new(
                StatusCode::UNAUTHORIZED,
                t!("auth.session_ended", locale = &context.locale).to_string(),
            ));
        }
    }

    Ok((user, claims.sid))
}

pub async fn active_sessions(
    context: &Context,
    user_id: Uuid,
) -> color_eyre::Result<Vec<crate::model::auth::user_session::UserSession>> {
    let (sessions, _) = user_session_repository::search(
        context,
        &user_session_repository::UserSessionSearchParams {
            filter: user_session_repository::UserSessionFilter {
                user_id: Some(user_id),
                expires_at_from: Some(strictly_after(Timestamp::now())),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .await?;
    Ok(sessions)
}

pub async fn shorten_refresh_expiry(
    context: &Context,
    token: RefreshToken,
    expires_at: jiff::Timestamp,
) -> color_eyre::Result<()> {
    if token.expires_at > expires_at {
        refresh_token_repository::bulk_update(
            context,
            &[token.id],
            refresh_token_repository::RefreshTokenChangeset {
                expires_at: Some(expires_at),
                ..Default::default()
            },
        )
        .await?;
    }
    Ok(())
}

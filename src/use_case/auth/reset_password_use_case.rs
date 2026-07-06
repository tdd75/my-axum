use crate::repository::user_repository::UserChangeset;
use crate::{
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::auth_dto::ResetPasswordDTO,
    service::{
        auth::{session_service, verification_service},
        user_service,
    },
    util::auth::password::hash_password_string,
};
use axum::http::StatusCode;

pub async fn execute(
    context: &Context,
    dto: ResetPasswordDTO,
) -> Result<ResponseDTO<()>, ErrorDTO> {
    user_service::validate_password(&dto.new_password, &context.locale)?;
    let (user, _) = verification_service::check_reset_otp(context, &dto.email, &dto.otp).await?;

    let hash = hash_password_string(&dto.new_password)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    let changeset = UserChangeset {
        password: Some(hash),
        ..Default::default()
    };
    let user_id = user.id;
    let user = user_service::update_for_email(context, &user, changeset).await?;
    // The emailed code proved ownership.
    if user.email_verified_at.is_none() {
        user_service::confirm_email(context, user).await?;
    }
    // Whoever knew the old password must not stay signed in.
    session_service::revoke_sessions(context, user_id).await?;

    tracing::info!("Password reset for user_id: {}", user_id);
    Ok(ResponseDTO::new(StatusCode::NO_CONTENT, ()))
}

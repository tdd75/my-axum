use axum::http::StatusCode;

use crate::{
    constant::ROLE_USER,
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::user_dto::{UserCreateDTO, UserDTO},
    repository::user_repository::{self, NewUser},
    service::user_service,
    util::auth::password,
};

pub async fn execute(
    context: &Context,
    dto: UserCreateDTO,
) -> Result<ResponseDTO<UserDTO>, ErrorDTO> {
    // Validate email format first
    user_service::validate_email_format(&dto.email, &context.locale)?;

    // Validate password strength
    user_service::validate_password(&dto.password, &context.locale)?;

    let phone = user_service::normalize_phone(dto.phone.as_deref(), &context.locale)?;
    let role = dto.role.unwrap_or_else(|| ROLE_USER.to_string());
    user_service::validate_role(&role, &context.locale)?;

    // Check for email uniqueness
    user_service::validate_unique_email(context, &dto.email, None).await?;

    // Hash the password before storing
    let hashed_password = password::hash_password_string(&dto.password)
        .await
        .map_err(ErrorDTO::map_internal_error)?;

    let user = NewUser {
        email: user_service::normalize_email(&dto.email),
        password: hashed_password,
        role,
        first_name: dto.first_name,
        last_name: dto.last_name,
        phone,
        ..Default::default()
    };

    let user_model = user_repository::create(context, user)
        .await
        .map_err(ErrorDTO::map_internal_error)?;

    let user_dto = user_service::model_to_dto(context, &user_model).await?;

    if let Err(e) = user_service::send_verification_email(context, &user_model).await {
        tracing::warn!("Failed to queue verification email: {}", e.message);
    }

    Ok(ResponseDTO::new(StatusCode::CREATED, user_dto))
}

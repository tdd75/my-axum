use crate::repository::user_repository::UserChangeset;
use axum::http::StatusCode;
use uuid::Uuid;

use crate::{
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::user_dto::{UserDTO, UserStatusDTO},
    repository::user_repository,
    service::{auth::session_service, user_service},
};

/// Locks or unlocks an account; locking also ends its sessions.
pub async fn execute(
    context: &Context,
    user_id: Uuid,
    dto: UserStatusDTO,
) -> Result<ResponseDTO<UserDTO>, ErrorDTO> {
    user_service::ensure_not_self(context, user_id, "user.cannot_disable_self")?;
    let user = user_service::read(context, user_id).await?;
    let mut changeset = UserChangeset::default();
    if dto.active {
        changeset.disabled_at = Some(None);
    } else if user.disabled_at.is_none() {
        changeset.disabled_at = Some(Some(jiff::Timestamp::now()));
    }
    let user = user_repository::update(context, user.id, changeset)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    if !dto.active {
        session_service::revoke_sessions(context, user.id).await?;
    }
    Ok(ResponseDTO::new(
        StatusCode::OK,
        user_service::admin_dto(context, &user).await?,
    ))
}

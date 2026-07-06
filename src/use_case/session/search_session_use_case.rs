use axum::http::StatusCode;

use crate::{
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::session_dto::SessionDTO,
    service::auth::session_service,
};

/// The devices signed in to the account, most recently active first.
pub async fn execute(context: &Context) -> Result<ResponseDTO<Vec<SessionDTO>>, ErrorDTO> {
    let user = session_service::require_user(context)?;
    let sessions = session_service::active_sessions(context, user.id)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    Ok(ResponseDTO::new(
        StatusCode::OK,
        sessions
            .into_iter()
            .map(|session| SessionDTO::from_model(session, context.session_id))
            .collect(),
    ))
}

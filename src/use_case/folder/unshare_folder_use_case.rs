use axum::http::StatusCode;
use uuid::Uuid;

use crate::{
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    repository::folder_repository,
    service::folder_service,
};

pub async fn execute(context: &Context, id: Uuid) -> Result<ResponseDTO<()>, ErrorDTO> {
    let folder = folder_service::find_owned(context, id).await?;
    folder_repository::bulk_update(
        context,
        &[folder.id],
        folder_repository::FolderChangeset {
            share_token: Some(None),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    Ok(ResponseDTO::new(StatusCode::NO_CONTENT, ()))
}

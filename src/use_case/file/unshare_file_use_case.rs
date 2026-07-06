use axum::http::StatusCode;
use uuid::Uuid;

use crate::{
    constant::UploadKind,
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    repository::upload_repository::{self, UploadChangeset},
    service::upload_service,
};

pub async fn execute(context: &Context, id: Uuid) -> Result<ResponseDTO<()>, ErrorDTO> {
    let upload = upload_service::find_attached(context, id, UploadKind::File).await?;
    upload_repository::bulk_update(
        context,
        &[upload.id],
        UploadChangeset {
            share_token: Some(None),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    Ok(ResponseDTO::new(StatusCode::NO_CONTENT, ()))
}

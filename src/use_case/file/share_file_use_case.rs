use axum::http::StatusCode;
use uuid::Uuid;

use crate::{
    constant::UploadKind,
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::file_dto::FileDTO,
    repository::upload_repository::{self, UploadChangeset},
    service::upload_service,
};

/// Turns on a public link for the file, reusing the existing one.
pub async fn execute(context: &Context, id: Uuid) -> Result<ResponseDTO<FileDTO>, ErrorDTO> {
    let mut upload = upload_service::find_attached(context, id, UploadKind::File).await?;
    if upload.share_token.is_none() {
        let token = uuid::Uuid::new_v4().simple().to_string();
        upload = upload_repository::update(
            context,
            upload.id,
            UploadChangeset {
                share_token: Some(Some(token)),
                ..Default::default()
            },
        )
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    }
    Ok(ResponseDTO::new(
        StatusCode::OK,
        upload_service::file_dto(context, upload).await?,
    ))
}

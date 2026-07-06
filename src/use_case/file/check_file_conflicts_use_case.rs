use std::collections::HashSet;
use uuid::Uuid;

use axum::http::StatusCode;

use crate::util::text::nfc;
use crate::{
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::file_dto::{FileConflictCheckDTO, FileConflictDTO},
    repository::upload_repository,
    service::{folder_service, upload_service},
};

/// Returns which of the given names already exist in a folder.
pub async fn execute(
    context: &Context,
    user_id: Uuid,
    dto: FileConflictCheckDTO,
) -> Result<ResponseDTO<FileConflictDTO>, ErrorDTO> {
    folder_service::ensure_target(context, dto.folder_id).await?;
    let existing: HashSet<String> = upload_repository::search(
        context,
        &upload_repository::UploadSearchParams {
            filter: upload_repository::UploadFilter {
                folder_id: Some(dto.folder_id),
                ..upload_service::attached_files(user_id)
            },
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?
    .0
    .into_iter()
    .filter_map(|upload| upload.name)
    .collect();
    let mut seen = HashSet::new();
    let names = dto
        .names
        .into_iter()
        .filter(|name| existing.contains(&nfc(name)) && seen.insert(name.clone()))
        .collect();

    Ok(ResponseDTO::new(StatusCode::OK, FileConflictDTO { names }))
}

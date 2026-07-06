use axum::http::StatusCode;
use rust_i18n::t;
use uuid::Uuid;

use crate::{
    constant::{UPLOAD_STATUS_ATTACHED, UploadKind},
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::file_dto::FileMoveDTO,
    repository::{folder_repository, upload_repository},
    service::folder_service,
};

/// Moves files and folders into another folder, or to the top level.
pub async fn execute(
    context: &Context,
    user_id: Uuid,
    dto: FileMoveDTO,
) -> Result<ResponseDTO<()>, ErrorDTO> {
    folder_service::ensure_target(context, dto.target_id).await?;

    let (_, file_count) = upload_repository::search(
        context,
        &upload_repository::UploadSearchParams {
            filter: upload_repository::UploadFilter {
                ids: Some(&dto.file_ids),
                user_id: Some(user_id),
                kind: Some(UploadKind::File.as_ref()),
                statuses: Some(&[UPLOAD_STATUS_ATTACHED]),
                ..Default::default()
            },
            page_size: Some(0),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    let folders = folder_repository::find_by_user(context, user_id)
        .await
        .map_err(ErrorDTO::map_internal_error)?;
    let folder_count = folders
        .iter()
        .filter(|folder| dto.folder_ids.contains(&folder.id))
        .count();
    if file_count != dto.file_ids.len() || folder_count != dto.folder_ids.len() {
        return Err(ErrorDTO::new(
            StatusCode::NOT_FOUND,
            t!("file.not_found", locale = &context.locale).to_string(),
        ));
    }
    if let Some(target) = dto.target_id
        && folder_service::with_descendants(&folders, &dto.folder_ids).contains(&target)
    {
        return Err(ErrorDTO::new(
            StatusCode::BAD_REQUEST,
            t!("folder.move_into_itself", locale = &context.locale).to_string(),
        ));
    }

    upload_repository::bulk_update(
        context,
        &dto.file_ids,
        upload_repository::UploadChangeset {
            folder_id: Some(dto.target_id),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    folder_repository::bulk_update(
        context,
        &dto.folder_ids,
        folder_repository::FolderChangeset {
            parent_id: Some(dto.target_id),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    Ok(ResponseDTO::new(StatusCode::NO_CONTENT, ()))
}

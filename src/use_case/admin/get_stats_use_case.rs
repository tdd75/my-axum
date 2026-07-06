use crate::service::upload_usage_service;
use axum::http::StatusCode;

use crate::{
    constant::{ROLE_ADMIN, UploadKind},
    core::{
        context::Context,
        dto::{error_dto::ErrorDTO, response_dto::ResponseDTO},
    },
    dto::admin_dto::AdminStatsDTO,
    repository::user_repository,
};

pub async fn execute(context: &Context) -> Result<ResponseDTO<AdminStatsDTO>, ErrorDTO> {
    let (_, user_count) = user_repository::search(
        context,
        &user_repository::UserSearchParams {
            page_size: Some(0),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    let (_, admin_count) = user_repository::search(
        context,
        &user_repository::UserSearchParams {
            filter: user_repository::UserFilter {
                role: Some(ROLE_ADMIN),
                ..Default::default()
            },
            page_size: Some(0),
            ..Default::default()
        },
    )
    .await
    .map_err(ErrorDTO::map_internal_error)?;
    let usage = upload_usage_service::total_usage(context, UploadKind::File.as_ref())
        .await
        .map_err(ErrorDTO::map_internal_error)?;

    Ok(ResponseDTO::new(
        StatusCode::OK,
        AdminStatsDTO {
            user_count,
            admin_count,
            file_count: usage.file_count,
            used_bytes: usage.used_bytes,
            shared_count: usage.shared_count,
        },
    ))
}

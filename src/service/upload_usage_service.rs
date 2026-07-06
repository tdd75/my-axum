use crate::{
    constant::{UPLOAD_STATUS_ATTACHED, UPLOAD_STATUS_PENDING},
    core::context::Context,
    model::upload::Upload,
    repository::upload_repository::{self, UploadFilter, UploadSearchParams},
};
use color_eyre::Result;
use std::collections::HashMap;
use uuid::Uuid;

/// Bytes a user holds for a kind, counting uploads still in progress.
pub async fn used_bytes(context: &Context, user_id: Uuid, kind: &str) -> Result<u64> {
    let uploads = counted_uploads(context, user_id, kind).await?;
    Ok(uploads.iter().map(|upload| upload.size.max(0) as u64).sum())
}

/// Bytes used, as for quotas, and the extensions of attached uploads, most common first.
pub async fn used_bytes_and_extensions(
    context: &Context,
    user_id: Uuid,
    kind: &str,
) -> Result<(u64, Vec<String>)> {
    let uploads = counted_uploads(context, user_id, kind).await?;
    let used = uploads.iter().map(|upload| upload.size.max(0) as u64).sum();
    let mut counts = HashMap::<String, usize>::new();
    for upload in &uploads {
        if upload.status != UPLOAD_STATUS_ATTACHED {
            continue;
        }
        if let Some(extension) = upload.name.as_deref().and_then(extension_of) {
            *counts.entry(extension).or_default() += 1;
        }
    }
    let mut extensions: Vec<_> = counts.into_iter().collect();
    extensions.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok((
        used,
        extensions
            .into_iter()
            .map(|(extension, _)| extension)
            .collect(),
    ))
}

fn extension_of(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty()
        && (1..=10).contains(&extension.chars().count())
        && extension.chars().all(char::is_alphanumeric))
    .then(|| extension.to_lowercase())
}

fn usage_filter(kind: &str) -> UploadFilter<'_> {
    UploadFilter {
        kind: Some(kind),
        statuses: Some(&[UPLOAD_STATUS_ATTACHED, UPLOAD_STATUS_PENDING]),
        ..Default::default()
    }
}

async fn counted_uploads(context: &Context, user_id: Uuid, kind: &str) -> Result<Vec<Upload>> {
    let (uploads, _) = upload_repository::search(
        context,
        &UploadSearchParams {
            filter: UploadFilter {
                user_id: Some(user_id),
                ..usage_filter(kind)
            },
            ..Default::default()
        },
    )
    .await?;
    Ok(uploads)
}

#[derive(Debug, Default, Clone, Copy)]
pub struct UploadUsage {
    pub file_count: u64,
    /// Includes uploads still in progress, matching quota checks.
    pub used_bytes: u64,
    pub shared_count: u64,
}

impl UploadUsage {
    fn add(&mut self, upload: &Upload) {
        self.used_bytes += upload.size.max(0) as u64;
        if upload.status == UPLOAD_STATUS_ATTACHED {
            self.file_count += 1;
        }
        if upload.share_token.is_some() {
            self.shared_count += 1;
        }
    }
}

pub async fn usage_by_users(
    context: &Context,
    user_ids: &[Uuid],
    kind: &str,
) -> Result<HashMap<Uuid, UploadUsage>> {
    let mut usage = HashMap::new();
    if user_ids.is_empty() {
        return Ok(usage);
    }
    let (uploads, _) = upload_repository::search(
        context,
        &UploadSearchParams {
            filter: UploadFilter {
                user_ids: Some(user_ids),
                ..usage_filter(kind)
            },
            ..Default::default()
        },
    )
    .await?;
    for upload in &uploads {
        usage
            .entry(upload.user_id)
            .or_insert_with(UploadUsage::default)
            .add(upload);
    }
    Ok(usage)
}

pub async fn total_usage(context: &Context, kind: &str) -> Result<UploadUsage> {
    let (uploads, _) = upload_repository::search(
        context,
        &UploadSearchParams {
            filter: usage_filter(kind),
            ..Default::default()
        },
    )
    .await?;
    let mut usage = UploadUsage::default();
    for upload in &uploads {
        usage.add(upload);
    }
    Ok(usage)
}

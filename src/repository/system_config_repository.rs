use crate::core::context::Context;
use crate::core::db::filter::escape_like;
use crate::core::db::pagination::calculate_offset;
use crate::model::system_config::SystemConfig;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct SystemConfigFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub key: Option<&'a str>,
    pub value: Option<&'a str>,
    pub updated_at_from: Option<Timestamp>,
    pub updated_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct SystemConfigSearchParams<'a> {
    pub filter: SystemConfigFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &SystemConfigSearchParams<'_>,
) -> Result<(Vec<SystemConfig>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = SystemConfig::fields();
    let mut query = Query::<List<SystemConfig>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.key {
        query = query.filter(fields.key().eq(value));
    }
    if let Some(value) = filter.value {
        query = query.filter(
            fields
                .value()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(from) = filter.updated_at_from {
        query = query.filter(fields.updated_at().ge(from));
    }
    if let Some(to) = filter.updated_at_to {
        query = query.filter(fields.updated_at().le(to));
    }

    let mut txn = context.txn();
    let total_count = if let Some(page_size) = params.page_size {
        let total = query.clone().count().exec(&mut txn).await? as usize;
        if total == 0 || page_size == 0 {
            return Ok((Vec::new(), total));
        }
        Some(total)
    } else {
        None
    };

    let mut query = query.order_by(fields.id().desc());
    if let Some(size) = params.page_size {
        let offset = calculate_offset(params.page, size);
        query = query.limit(size as usize).offset(offset as usize);
    }
    let rows = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(rows.len());
    Ok((rows, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<SystemConfig>> {
    Ok(SystemConfig::filter(SystemConfig::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_key(context: &Context, key: &str) -> Result<Option<SystemConfig>> {
    Ok(SystemConfig::filter(SystemConfig::fields().key().eq(key))
        .first()
        .exec(&mut context.txn())
        .await?)
}

// ===== Create =====

pub struct NewSystemConfig {
    pub key: String,
    pub value: String,
}

pub async fn create(context: &Context, new: NewSystemConfig) -> Result<SystemConfig> {
    let mut created = bulk_create(context, vec![new]).await?;
    created
        .pop()
        .ok_or_else(|| eyre!("SystemConfig not created"))
}

pub async fn bulk_create(
    context: &Context,
    items: Vec<NewSystemConfig>,
) -> Result<Vec<SystemConfig>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = SystemConfig::create_many();
    for new in items {
        batch = batch.item(
            SystemConfig::create()
                .key(new.key)
                .value(new.value)
                .updated_at(now),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct SystemConfigChangeset {
    pub value: Option<String>,
}

pub async fn update(
    context: &Context,
    id: Uuid,
    changeset: SystemConfigChangeset,
) -> Result<SystemConfig> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("SystemConfig not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: SystemConfigChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<SystemConfig>>::all()
        .filter(SystemConfig::fields().id().in_list(ids.to_vec()));
    let mut query = <SystemConfig as toasty::schema::Model>::wrap_query(query)
        .update()
        .updated_at(Timestamp::now());
    if let Some(value) = changeset.value {
        query = query.value(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: SystemConfig) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<SystemConfig>>::all()
        .filter(SystemConfig::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

use crate::core::context::Context;
use crate::model::system_config::SystemConfig;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewSystemConfig {
    pub key: String,
    pub value: String,
}

pub async fn create(context: &Context, new: NewSystemConfig) -> Result<SystemConfig> {
    let mut txn = context.txn();
    Ok(SystemConfig::create()
        .key(new.key)
        .value(new.value)
        .updated_at(now_rfc3339())
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct SystemConfigFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub key: Option<&'a str>,
    pub value: Option<&'a str>,
    pub updated_at: Option<&'a str>,
}

impl SystemConfigFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<SystemConfig>> {
        let fields = SystemConfig::fields();
        let mut query = Query::<List<SystemConfig>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.key {
            query = query.filter(fields.key().eq(value));
        }
        if let Some(value) = self.value {
            query = query.filter(fields.value().eq(value));
        }
        if let Some(value) = self.updated_at {
            query = query.filter(fields.updated_at().eq(value));
        }
        query
    }
}

changeset!(SystemConfigChangeset { value: String });

repository_crud!(
    SystemConfig,
    SystemConfigFilter,
    SystemConfigChangeset,
    id.desc
);
paged_search!(SystemConfig, SystemConfigFilter, SystemConfigSearchParams);

async fn write_changes(
    context: &Context,
    filter: SystemConfigFilter<'_>,
    changes: SystemConfigChangeset,
) -> Result<()> {
    let mut query = <SystemConfig as toasty::schema::Model>::wrap_query(filter.query())
        .update()
        .updated_at(now_rfc3339());
    if let Some(value) = changes.value {
        query = query.value(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn find_all(context: &Context) -> Result<Vec<SystemConfig>> {
    find_many(context, Default::default()).await
}

pub async fn find_by_key(context: &Context, key: &str) -> Result<Option<SystemConfig>> {
    find_one(
        context,
        SystemConfigFilter {
            key: Some(key),
            ..Default::default()
        },
    )
    .await
}

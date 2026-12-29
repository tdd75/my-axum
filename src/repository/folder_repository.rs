use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::model::folder::Folder;
use crate::util::text::nfc;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewFolder {
    pub user_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
}

pub async fn create(context: &Context, new: NewFolder) -> Result<Folder> {
    let mut txn = context.txn();
    Ok(Folder::create()
        .user_id(new.user_id)
        .parent_id(new.parent_id)
        .name(nfc(&new.name))
        .created_at(now_rfc3339())
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct FolderFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub parent_id: FieldFilter<Uuid>,
    pub name: Option<&'a str>,
    pub share_token: FieldFilter<&'a str>,
    pub created_at: Option<&'a str>,
}

impl FolderFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<Folder>> {
        let fields = Folder::fields();
        let mut query = Query::<List<Folder>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        query = self.parent_id.apply_eq(query, fields.parent_id());
        if let Some(value) = self.name {
            query = query.filter(fields.name().eq(value));
        }
        query = self.share_token.apply_eq(query, fields.share_token());
        if let Some(value) = self.created_at {
            query = query.filter(fields.created_at().eq(value));
        }
        query
    }
}

changeset!(FolderChangeset {
    parent_id: Option<Uuid>,
    name: String,
    share_token: Option<String>,
});

repository_crud!(Folder, FolderFilter, FolderChangeset, name.asc);
paged_search!(Folder, FolderFilter, FolderSearchParams);

async fn write_changes(
    context: &Context,
    filter: FolderFilter<'_>,
    changes: FolderChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <Folder as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.parent_id {
        query = query.parent_id(value);
    }
    if let Some(value) = changes.name {
        query = query.name(nfc(&value));
    }
    if let Some(value) = changes.share_token {
        query = query.share_token(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Folder>> {
    find_many(
        context,
        FolderFilter {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn find_by_share_token(context: &Context, token: &str) -> Result<Option<Folder>> {
    find_one(
        context,
        FolderFilter {
            share_token: FieldFilter::Value(token),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_ids(context: &Context, ids: &[Uuid]) -> Result<()> {
    delete_many(
        context,
        FolderFilter {
            ids: Some(ids),
            ..Default::default()
        },
    )
    .await
}

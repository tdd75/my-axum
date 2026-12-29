use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::core::db::{ordering::SortOrder, pagination::calculate_offset};
use crate::model::upload::Upload;
use crate::util::text::nfc;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::Executor;
use toasty::stmt::{List, Query};
use uuid::Uuid;

#[derive(Default, Clone)]
pub struct NewUpload {
    pub user_id: Uuid,
    pub kind: String,
    pub object_key: String,
    pub folder_id: Option<Uuid>,
    pub name: Option<String>,
    pub thumbnail_key: Option<String>,
    pub storyboard_key: Option<String>,
    pub share_token: Option<String>,
    pub content_type: String,
    pub size: i64,
    pub status: String,
}

pub async fn create(context: &Context, new: NewUpload) -> Result<Upload> {
    let mut txn = context.txn();
    Ok(Upload::create()
        .user_id(new.user_id)
        .kind(new.kind)
        .object_key(new.object_key)
        .folder_id(new.folder_id)
        .name(new.name.as_deref().map(nfc))
        .thumbnail_key(new.thumbnail_key)
        .storyboard_key(new.storyboard_key)
        .share_token(new.share_token)
        .content_type(new.content_type)
        .size(new.size)
        .status(new.status)
        .created_at(now_rfc3339())
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct UploadFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub user_ids: Option<&'a [Uuid]>,
    pub kind: Option<&'a str>,
    pub status: Option<&'a str>,
    pub created_at: Option<&'a str>,
    pub statuses: Option<&'a [&'a str]>,
    pub folder_ids: Option<&'a [Uuid]>,
    pub name: FieldFilter<&'a str>,
    pub object_key: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub size: Option<i64>,
    pub folder_id: FieldFilter<Uuid>,
    pub share_token: FieldFilter<&'a str>,
    pub thumbnail_key: FieldFilter<&'a str>,
    pub storyboard_key: FieldFilter<&'a str>,
    pub created_before: Option<&'a str>,
    pub created_after: Option<&'a str>,
}

impl UploadFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
            || self.folder_ids == Some(&[])
            || self.user_ids == Some(&[])
            || self.statuses == Some(&[])
    }

    fn query(&self) -> Query<List<Upload>> {
        let mut query = Query::<List<Upload>>::all();
        let fields = Upload::fields();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(id) = self.user_id {
            query = query.filter(fields.user_id().eq(id));
        }
        if let Some(ids) = self.user_ids {
            query = query.filter(fields.user_id().in_list(ids.to_vec()));
        }
        if let Some(kind) = self.kind {
            query = query.filter(fields.kind().eq(kind));
        }
        if let Some(value) = self.status {
            query = query.filter(fields.status().eq(value));
        }
        if let Some(value) = self.created_at {
            query = query.filter(fields.created_at().eq(value));
        }
        if let Some(statuses) = self.statuses {
            query = query.filter(
                fields
                    .status()
                    .in_list(statuses.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
            );
        }
        if let Some(ids) = self.folder_ids {
            query = query.filter(
                fields
                    .folder_id()
                    .in_list(ids.iter().copied().map(Some).collect::<Vec<_>>()),
            );
        }
        if let Some(before) = self.created_before {
            query = query.filter(fields.created_at().lt(before));
        }
        if let Some(after) = self.created_after {
            query = query.filter(fields.created_at().gt(after));
        }
        if let Some(value) = self.object_key {
            query = query.filter(fields.object_key().eq(value));
        }
        if let Some(value) = self.content_type {
            query = query.filter(fields.content_type().eq(value));
        }
        if let Some(value) = self.size {
            query = query.filter(fields.size().eq(value));
        }
        query = self.name.apply_eq(query, fields.name());
        query = self.folder_id.apply_eq(query, fields.folder_id());
        query = self.share_token.apply_eq(query, fields.share_token());
        query = self.thumbnail_key.apply_eq(query, fields.thumbnail_key());
        self.storyboard_key.apply_eq(query, fields.storyboard_key())
    }
}

changeset!(UploadChangeset {
    kind: String,
    folder_id: Option<Uuid>,
    name: Option<String>,
    thumbnail_key: Option<String>,
    storyboard_key: Option<String>,
    share_token: Option<String>,
    content_type: String,
    size: i64,
    status: String,
});

repository_crud!(Upload, UploadFilter, UploadChangeset, id.desc);

async fn write_changes(
    context: &Context,
    filter: UploadFilter<'_>,
    changes: UploadChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <Upload as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.kind {
        query = query.kind(value);
    }
    if let Some(value) = changes.folder_id {
        query = query.folder_id(value);
    }
    if let Some(value) = changes.name {
        query = query.name(value.as_deref().map(nfc));
    }
    if let Some(value) = changes.thumbnail_key {
        query = query.thumbnail_key(value);
    }
    if let Some(value) = changes.storyboard_key {
        query = query.storyboard_key(value);
    }
    if let Some(value) = changes.share_token {
        query = query.share_token(value);
    }
    if let Some(value) = changes.content_type {
        query = query.content_type(value);
    }
    if let Some(value) = changes.size {
        query = query.size(value);
    }
    if let Some(value) = changes.status {
        query = query.status(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub enum UploadOrderByField {
    Name,
    Size,
    CreatedAt,
}

#[derive(Default)]
pub struct UploadSearchParams<'a> {
    pub filter: UploadFilter<'a>,
    pub name_contains: Option<&'a str>,
    pub extensions: &'a [&'a str],
    pub content_type_prefixes: Option<&'a [&'a str]>,
    pub order_by: &'a [(UploadOrderByField, SortOrder)],
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &UploadSearchParams<'_>,
) -> Result<(Vec<Upload>, usize)> {
    let mut txn = context.txn();
    if params.filter.matches_nothing() {
        return Ok((Vec::new(), 0));
    }
    let mut query = params.filter.query();
    if let Some(prefixes) = params.content_type_prefixes {
        let matches = prefixes
            .iter()
            .map(|prefix| {
                Upload::fields()
                    .content_type()
                    .starts_with(prefix.to_string())
            })
            .reduce(|any, next| any.or(next));
        if let Some(matches) = matches {
            query = query.filter(matches);
        }
    }
    // Postgres needs ILIKE to ignore case; SQLite's LIKE already does.
    let native_ilike = txn.capability().native_ilike;
    let name_like = |pattern: String| {
        if native_ilike {
            Upload::fields().name().ilike(pattern)
        } else {
            Upload::fields().name().like_with_escape(pattern, '\\')
        }
    };
    if let Some(name) = params.name_contains {
        query = query.filter(name_like(format!("%{}%", escape_like(&nfc(name)))));
    }
    let any_extension = params
        .extensions
        .iter()
        .map(|extension| name_like(format!("%.{}", escape_like(&nfc(extension)))))
        .reduce(|any, next| any.or(next));
    if let Some(any_extension) = any_extension {
        query = query.filter(any_extension);
    }
    let total_count = query.clone().count().exec(&mut txn).await? as usize;

    for (field, order) in params.order_by {
        query = match (field, order) {
            (UploadOrderByField::Name, SortOrder::Asc) => {
                query.order_by(Upload::fields().name().asc())
            }
            (UploadOrderByField::Name, SortOrder::Desc) => {
                query.order_by(Upload::fields().name().desc())
            }
            (UploadOrderByField::Size, SortOrder::Asc) => {
                query.order_by(Upload::fields().size().asc())
            }
            (UploadOrderByField::Size, SortOrder::Desc) => {
                query.order_by(Upload::fields().size().desc())
            }
            (UploadOrderByField::CreatedAt, SortOrder::Asc) => {
                query.order_by(Upload::fields().id().asc())
            }
            (UploadOrderByField::CreatedAt, SortOrder::Desc) => {
                query.order_by(Upload::fields().id().desc())
            }
        };
    }
    let mut query = query.order_by(Upload::fields().id().desc());
    if let Some(page_size) = params.page_size {
        query = query.limit(page_size as usize);
        let offset = calculate_offset(params.page, page_size) as usize;
        if offset > 0 {
            query = query.offset(offset);
        }
    }
    Ok((query.exec(&mut txn).await?, total_count))
}

/// Makes `%`, `_` and `\` match literally; `\` is also the default LIKE escape in Postgres.
fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub async fn find_by_object_key(context: &Context, object_key: &str) -> Result<Option<Upload>> {
    find_one(
        context,
        UploadFilter {
            object_key: Some(object_key),
            ..Default::default()
        },
    )
    .await
}

pub async fn find_by_share_token(context: &Context, token: &str) -> Result<Option<Upload>> {
    find_one(
        context,
        UploadFilter {
            share_token: FieldFilter::Value(token),
            ..Default::default()
        },
    )
    .await
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Upload>> {
    find_many(
        context,
        UploadFilter {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_object_keys(context: &Context, object_keys: &[String]) -> Result<()> {
    if object_keys.is_empty() {
        return Ok(());
    }

    let mut txn = context.txn();
    Query::<List<Upload>>::all()
        .filter(Upload::fields().object_key().in_list(object_keys.to_vec()))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

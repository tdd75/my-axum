use crate::core::context::Context;
use crate::core::db::filter::escape_like;
use crate::core::db::pagination::calculate_offset;
use crate::model::feedback::Feedback;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct FeedbackFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub kind: Option<&'a str>,
    pub status: Option<&'a str>,
    pub title: Option<&'a str>,
    pub message: Option<&'a str>,
    pub page_url: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub admin_note: Option<&'a str>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
    pub updated_at_from: Option<Timestamp>,
    pub updated_at_to: Option<Timestamp>,
}

#[derive(Default)]
pub struct FeedbackSearchParams<'a> {
    pub filter: FeedbackFilter<'a>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &FeedbackSearchParams<'_>,
) -> Result<(Vec<Feedback>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((Vec::new(), 0));
    }

    let fields = Feedback::fields();
    let mut query = Query::<List<Feedback>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.user_id {
        query = query.filter(fields.user_id().eq(value));
    }
    if let Some(value) = filter.kind {
        query = query.filter(fields.kind().eq(value));
    }
    if let Some(value) = filter.status {
        query = query.filter(fields.status().eq(value));
    }
    if let Some(value) = filter.title {
        query = query.filter(
            fields
                .title()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.message {
        query = query.filter(
            fields
                .message()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.page_url {
        query = query.filter(
            fields
                .page_url()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.user_agent {
        query = query.filter(
            fields
                .user_agent()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.admin_note {
        query = query.filter(
            fields
                .admin_note()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(from) = filter.created_at_from {
        query = query.filter(fields.created_at().ge(from));
    }
    if let Some(to) = filter.created_at_to {
        query = query.filter(fields.created_at().le(to));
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

    let mut query = query.order_by(fields.created_at().desc());
    if let Some(size) = params.page_size {
        let offset = calculate_offset(params.page, size);
        query = query.limit(size as usize).offset(offset as usize);
    }
    let rows = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(rows.len());
    Ok((rows, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<Feedback>> {
    Ok(Feedback::filter(Feedback::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

// ===== Create =====

pub struct NewFeedback {
    pub user_id: Uuid,
    pub kind: String,
    pub status: String,
    pub title: String,
    pub message: String,
    pub page_url: String,
    pub user_agent: String,
}

pub async fn create(context: &Context, new: NewFeedback) -> Result<Feedback> {
    let mut created = bulk_create(context, vec![new]).await?;
    created.pop().ok_or_else(|| eyre!("Feedback not created"))
}

pub async fn bulk_create(context: &Context, items: Vec<NewFeedback>) -> Result<Vec<Feedback>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let mut batch = Feedback::create_many();
    for new in items {
        batch = batch.item(
            Feedback::create()
                .user_id(new.user_id)
                .kind(new.kind)
                .status(new.status)
                .title(new.title)
                .message(new.message)
                .page_url(new.page_url)
                .user_agent(new.user_agent)
                .admin_note(String::new())
                .created_at(now)
                .updated_at(now),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
#[must_use]
pub struct FeedbackChangeset {
    pub kind: Option<String>,
    pub status: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub page_url: Option<String>,
    pub user_agent: Option<String>,
    pub admin_note: Option<String>,
}

pub async fn update(context: &Context, id: Uuid, changeset: FeedbackChangeset) -> Result<Feedback> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("Feedback not found"))
}

pub async fn bulk_update(
    context: &Context,
    ids: &[Uuid],
    changeset: FeedbackChangeset,
) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query =
        Query::<List<Feedback>>::all().filter(Feedback::fields().id().in_list(ids.to_vec()));
    let mut query = <Feedback as toasty::schema::Model>::wrap_query(query)
        .update()
        .updated_at(Timestamp::now());
    if let Some(value) = changeset.kind {
        query = query.kind(value);
    }
    if let Some(value) = changeset.status {
        query = query.status(value);
    }
    if let Some(value) = changeset.title {
        query = query.title(value);
    }
    if let Some(value) = changeset.message {
        query = query.message(value);
    }
    if let Some(value) = changeset.page_url {
        query = query.page_url(value);
    }
    if let Some(value) = changeset.user_agent {
        query = query.user_agent(value);
    }
    if let Some(value) = changeset.admin_note {
        query = query.admin_note(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: Feedback) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<Feedback>>::all()
        .filter(Feedback::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<Feedback>>::all()
        .filter(Feedback::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

use crate::core::context::Context;
use crate::model::feedback::Feedback;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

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
    let now = now_rfc3339();
    let mut txn = context.txn();
    Ok(Feedback::create()
        .user_id(new.user_id)
        .kind(new.kind)
        .status(new.status)
        .title(new.title)
        .message(new.message)
        .page_url(new.page_url)
        .user_agent(new.user_agent)
        .admin_note(String::new())
        .created_at(now.clone())
        .updated_at(now)
        .exec(&mut txn)
        .await?)
}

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
    pub created_at: Option<&'a str>,
    pub updated_at: Option<&'a str>,
}

impl FeedbackFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<Feedback>> {
        let fields = Feedback::fields();
        let mut query = Query::<List<Feedback>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        if let Some(value) = self.kind {
            query = query.filter(fields.kind().eq(value));
        }
        if let Some(value) = self.status {
            query = query.filter(fields.status().eq(value));
        }
        if let Some(value) = self.title {
            query = query.filter(fields.title().eq(value));
        }
        if let Some(value) = self.message {
            query = query.filter(fields.message().eq(value));
        }
        if let Some(value) = self.page_url {
            query = query.filter(fields.page_url().eq(value));
        }
        if let Some(value) = self.user_agent {
            query = query.filter(fields.user_agent().eq(value));
        }
        if let Some(value) = self.admin_note {
            query = query.filter(fields.admin_note().eq(value));
        }
        if let Some(value) = self.created_at {
            query = query.filter(fields.created_at().eq(value));
        }
        if let Some(value) = self.updated_at {
            query = query.filter(fields.updated_at().eq(value));
        }
        query
    }
}

changeset!(FeedbackChangeset {
    kind: String,
    status: String,
    title: String,
    message: String,
    page_url: String,
    user_agent: String,
    admin_note: String,
});

repository_crud!(Feedback, FeedbackFilter, FeedbackChangeset, created_at.desc);
paged_search!(Feedback, FeedbackFilter, FeedbackSearchParams);

async fn write_changes(
    context: &Context,
    filter: FeedbackFilter<'_>,
    changes: FeedbackChangeset,
) -> Result<()> {
    let mut query = <Feedback as toasty::schema::Model>::wrap_query(filter.query())
        .update()
        .updated_at(now_rfc3339());
    if let Some(value) = changes.kind {
        query = query.kind(value);
    }
    if let Some(value) = changes.status {
        query = query.status(value);
    }
    if let Some(value) = changes.title {
        query = query.title(value);
    }
    if let Some(value) = changes.message {
        query = query.message(value);
    }
    if let Some(value) = changes.page_url {
        query = query.page_url(value);
    }
    if let Some(value) = changes.user_agent {
        query = query.user_agent(value);
    }
    if let Some(value) = changes.admin_note {
        query = query.admin_note(value);
    }
    query.exec(&mut context.txn()).await?;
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

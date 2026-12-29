use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::model::auth::passkey_challenge::PasskeyChallenge;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewPasskeyChallenge {
    pub token: String,
    pub user_id: Option<Uuid>,
    pub state: String,
    pub expires_at: String,
}

pub async fn create(context: &Context, new: NewPasskeyChallenge) -> Result<PasskeyChallenge> {
    let mut txn = context.txn();
    Ok(PasskeyChallenge::create()
        .token(new.token)
        .user_id(new.user_id)
        .state(new.state)
        .expires_at(new.expires_at)
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct PasskeyChallengeFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub token: Option<&'a str>,
    pub user_id: FieldFilter<Uuid>,
    pub state: Option<&'a str>,
    pub expires_at: Option<&'a str>,
    pub expires_after: Option<&'a str>,
    pub expires_at_or_before: Option<&'a str>,
    pub expires_before: Option<&'a str>,
}

impl PasskeyChallengeFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<PasskeyChallenge>> {
        let fields = PasskeyChallenge::fields();
        let mut query = Query::<List<PasskeyChallenge>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.token {
            query = query.filter(fields.token().eq(value));
        }
        query = self.user_id.apply_eq(query, fields.user_id());
        if let Some(value) = self.state {
            query = query.filter(fields.state().eq(value));
        }
        if let Some(value) = self.expires_at {
            query = query.filter(fields.expires_at().eq(value));
        }
        if let Some(value) = self.expires_after {
            query = query.filter(fields.expires_at().gt(value));
        }
        if let Some(value) = self.expires_at_or_before {
            query = query.filter(fields.expires_at().le(value));
        }
        if let Some(value) = self.expires_before {
            query = query.filter(fields.expires_at().lt(value));
        }
        query
    }
}

changeset!(PasskeyChallengeChangeset {
    token: String,
    user_id: Option<Uuid>,
    state: String,
    expires_at: String,
});

repository_crud!(
    PasskeyChallenge,
    PasskeyChallengeFilter,
    PasskeyChallengeChangeset,
    id.desc
);
paged_search!(
    PasskeyChallenge,
    PasskeyChallengeFilter,
    PasskeyChallengeSearchParams
);

async fn write_changes(
    context: &Context,
    filter: PasskeyChallengeFilter<'_>,
    changes: PasskeyChallengeChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query =
        <PasskeyChallenge as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.token {
        query = query.token(value);
    }
    if let Some(value) = changes.user_id {
        query = query.user_id(value);
    }
    if let Some(value) = changes.state {
        query = query.state(value);
    }
    if let Some(value) = changes.expires_at {
        query = query.expires_at(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn find_by_token(context: &Context, token: &str) -> Result<Option<PasskeyChallenge>> {
    find_one(
        context,
        PasskeyChallengeFilter {
            token: Some(token),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_expires_at_before(context: &Context, before: &str) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<PasskeyChallenge>>::all()
        .filter(PasskeyChallenge::fields().expires_at().lt(before))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

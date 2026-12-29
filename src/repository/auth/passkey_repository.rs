use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::model::auth::passkey::Passkey;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewPasskey {
    pub user_id: Uuid,
    pub user_handle: Uuid,
    pub credential_id: String,
    pub name: String,
    pub credential: String,
}

pub async fn create(context: &Context, new: NewPasskey) -> Result<Passkey> {
    let mut txn = context.txn();
    Ok(Passkey::create()
        .user_id(new.user_id)
        .user_handle(new.user_handle)
        .credential_id(new.credential_id)
        .name(new.name)
        .credential(new.credential)
        .created_at(now_rfc3339())
        .last_used_at(None)
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct PasskeyFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub user_handle: Option<Uuid>,
    pub credential_id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub credential: Option<&'a str>,
    pub created_at: Option<&'a str>,
    pub last_used_at: FieldFilter<&'a str>,
}

impl PasskeyFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<Passkey>> {
        let fields = Passkey::fields();
        let mut query = Query::<List<Passkey>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        if let Some(value) = self.user_handle {
            query = query.filter(fields.user_handle().eq(value));
        }
        if let Some(value) = self.credential_id {
            query = query.filter(fields.credential_id().eq(value));
        }
        if let Some(value) = self.name {
            query = query.filter(fields.name().eq(value));
        }
        if let Some(value) = self.credential {
            query = query.filter(fields.credential().eq(value));
        }
        if let Some(value) = self.created_at {
            query = query.filter(fields.created_at().eq(value));
        }
        query = self.last_used_at.apply_eq(query, fields.last_used_at());
        query
    }
}

changeset!(PasskeyChangeset {
    name: String,
    credential: String,
    last_used_at: Option<String>,
});

repository_crud!(Passkey, PasskeyFilter, PasskeyChangeset, id.asc);
paged_search!(Passkey, PasskeyFilter, PasskeySearchParams);

async fn write_changes(
    context: &Context,
    filter: PasskeyFilter<'_>,
    changes: PasskeyChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <Passkey as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.name {
        query = query.name(value);
    }
    if let Some(value) = changes.credential {
        query = query.credential(value);
    }
    if let Some(value) = changes.last_used_at {
        query = query.last_used_at(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Vec<Passkey>> {
    find_many(
        context,
        PasskeyFilter {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn find_by_credential_id(
    context: &Context,
    credential_id: &str,
) -> Result<Option<Passkey>> {
    find_one(
        context,
        PasskeyFilter {
            credential_id: Some(credential_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<Passkey>>::all()
        .filter(Passkey::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

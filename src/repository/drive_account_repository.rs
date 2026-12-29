use crate::core::context::Context;
use crate::model::drive_account::DriveAccount;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

pub struct NewDriveAccount {
    pub user_id: Uuid,
    pub email: String,
    pub refresh_token: String,
}

pub async fn create(context: &Context, new: NewDriveAccount) -> Result<DriveAccount> {
    let mut txn = context.txn();
    Ok(DriveAccount::create()
        .user_id(new.user_id)
        .email(new.email)
        .refresh_token(new.refresh_token)
        .created_at(now_rfc3339())
        .exec(&mut txn)
        .await?)
}

#[derive(Default, Clone, Copy)]
pub struct DriveAccountFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub user_id: Option<Uuid>,
    pub email: Option<&'a str>,
    pub refresh_token: Option<&'a str>,
    pub created_at: Option<&'a str>,
}

impl DriveAccountFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<DriveAccount>> {
        let fields = DriveAccount::fields();
        let mut query = Query::<List<DriveAccount>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.user_id {
            query = query.filter(fields.user_id().eq(value));
        }
        if let Some(value) = self.email {
            query = query.filter(fields.email().eq(value));
        }
        if let Some(value) = self.refresh_token {
            query = query.filter(fields.refresh_token().eq(value));
        }
        if let Some(value) = self.created_at {
            query = query.filter(fields.created_at().eq(value));
        }
        query
    }
}

changeset!(DriveAccountChangeset {
    email: String,
    refresh_token: String,
});

repository_crud!(
    DriveAccount,
    DriveAccountFilter,
    DriveAccountChangeset,
    id.desc
);
paged_search!(DriveAccount, DriveAccountFilter, DriveAccountSearchParams);

async fn write_changes(
    context: &Context,
    filter: DriveAccountFilter<'_>,
    changes: DriveAccountChangeset,
) -> Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let mut query = <DriveAccount as toasty::schema::Model>::wrap_query(filter.query()).update();
    if let Some(value) = changes.email {
        query = query.email(value);
    }
    if let Some(value) = changes.refresh_token {
        query = query.refresh_token(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn find_by_user(context: &Context, user_id: Uuid) -> Result<Option<DriveAccount>> {
    find_one(
        context,
        DriveAccountFilter {
            user_id: Some(user_id),
            ..Default::default()
        },
    )
    .await
}

pub async fn delete_by_user_id(context: &Context, user_id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    Query::<List<DriveAccount>>::all()
        .filter(DriveAccount::fields().user_id().eq(user_id))
        .delete()
        .exec(&mut txn)
        .await?;
    Ok(())
}

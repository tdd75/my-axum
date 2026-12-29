use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::core::db::{ordering::SortOrder, pagination::calculate_offset};
use crate::model::user::User;
use crate::util::time::now_rfc3339;
use color_eyre::Result;
use toasty::stmt::{List, Query};
use uuid::Uuid;

#[derive(Default, Clone)]
pub struct NewUser {
    pub email: String,
    pub password: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub display_name: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,
    pub role: String,
    pub email_verified_at: Option<String>,
    pub google_linked_at: Option<String>,
    pub disabled_at: Option<String>,
    pub storage_quota_bytes: Option<i64>,
}

pub async fn create(context: &Context, new: NewUser) -> Result<User> {
    let mut txn = context.txn();

    let now = now_rfc3339();
    let current_user_id = context.user.as_ref().map(|u| u.id);
    let user = User::create()
        .email(new.email)
        .password(new.password)
        .first_name(new.first_name)
        .last_name(new.last_name)
        .display_name(new.display_name)
        .phone(new.phone)
        .avatar(new.avatar)
        .role(new.role)
        .email_verified_at(new.email_verified_at)
        .google_linked_at(new.google_linked_at)
        .disabled_at(new.disabled_at)
        .storage_quota_bytes(new.storage_quota_bytes)
        .created_at(Some(now.clone()))
        .updated_at(Some(now))
        .created_user_id(current_user_id)
        .updated_user_id(current_user_id)
        .exec(&mut txn)
        .await?;

    Ok(user)
}

#[derive(Default, Clone, Copy)]
pub struct UserFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub email: Option<&'a str>,
    pub password: Option<&'a str>,
    pub first_name: FieldFilter<&'a str>,
    pub last_name: FieldFilter<&'a str>,
    pub display_name: FieldFilter<&'a str>,
    pub phone: FieldFilter<&'a str>,
    pub avatar: FieldFilter<&'a str>,
    pub created_at: FieldFilter<&'a str>,
    pub updated_at: FieldFilter<&'a str>,
    pub created_user_id: FieldFilter<Uuid>,
    pub updated_user_id: FieldFilter<Uuid>,
    pub role: Option<&'a str>,
    pub email_verified_at: FieldFilter<&'a str>,
    pub google_linked_at: FieldFilter<&'a str>,
    pub disabled_at: FieldFilter<&'a str>,
    pub storage_quota_bytes: FieldFilter<i64>,
}

impl UserFilter<'_> {
    fn matches_nothing(&self) -> bool {
        self.ids == Some(&[])
    }

    fn query(&self) -> Query<List<User>> {
        let fields = User::fields();
        let mut query = Query::<List<User>>::all();
        if let Some(ids) = self.ids {
            query = query.filter(fields.id().in_list(ids.to_vec()));
        }
        if let Some(value) = self.email {
            query = query.filter(fields.email().eq(value));
        }
        if let Some(value) = self.password {
            query = query.filter(fields.password().eq(value));
        }
        query = self.first_name.apply_eq(query, fields.first_name());
        query = self.last_name.apply_eq(query, fields.last_name());
        query = self.display_name.apply_eq(query, fields.display_name());
        query = self.phone.apply_eq(query, fields.phone());
        query = self.avatar.apply_eq(query, fields.avatar());
        query = self.created_at.apply_eq(query, fields.created_at());
        query = self.updated_at.apply_eq(query, fields.updated_at());
        query = self
            .created_user_id
            .apply_eq(query, fields.created_user_id());
        query = self
            .updated_user_id
            .apply_eq(query, fields.updated_user_id());
        if let Some(value) = self.role {
            query = query.filter(fields.role().eq(value));
        }
        query = self
            .email_verified_at
            .apply_eq(query, fields.email_verified_at());
        query = self
            .google_linked_at
            .apply_eq(query, fields.google_linked_at());
        query = self.disabled_at.apply_eq(query, fields.disabled_at());
        query = self
            .storage_quota_bytes
            .apply_eq(query, fields.storage_quota_bytes());
        query
    }
}

changeset!(UserChangeset {
    email: String,
    password: String,
    first_name: Option<String>,
    last_name: Option<String>,
    display_name: Option<String>,
    phone: Option<String>,
    avatar: Option<String>,
    role: String,
    email_verified_at: Option<String>,
    google_linked_at: Option<String>,
    disabled_at: Option<String>,
    storage_quota_bytes: Option<i64>,
});

repository_crud!(User, UserFilter, UserChangeset, id.desc);

async fn write_changes(
    context: &Context,
    filter: UserFilter<'_>,
    changes: UserChangeset,
) -> Result<()> {
    let mut query = <User as toasty::schema::Model>::wrap_query(filter.query())
        .update()
        .updated_at(Some(now_rfc3339()))
        .updated_user_id(context.user.as_ref().map(|u| u.id));
    if let Some(value) = changes.email {
        query = query.email(value);
    }
    if let Some(value) = changes.password {
        query = query.password(value);
    }
    if let Some(value) = changes.first_name {
        query = query.first_name(value);
    }
    if let Some(value) = changes.last_name {
        query = query.last_name(value);
    }
    if let Some(value) = changes.display_name {
        query = query.display_name(value);
    }
    if let Some(value) = changes.phone {
        query = query.phone(value);
    }
    if let Some(value) = changes.avatar {
        query = query.avatar(value);
    }
    if let Some(value) = changes.role {
        query = query.role(value);
    }
    if let Some(value) = changes.email_verified_at {
        query = query.email_verified_at(value);
    }
    if let Some(value) = changes.google_linked_at {
        query = query.google_linked_at(value);
    }
    if let Some(value) = changes.disabled_at {
        query = query.disabled_at(value);
    }
    if let Some(value) = changes.storage_quota_bytes {
        query = query.storage_quota_bytes(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub enum UserOrderByField {
    Id,
    Email,
    FirstName,
    LastName,
    CreatedAt,
    UpdatedAt,
}

#[derive(Default)]
pub struct UserSearchParams<'a> {
    pub filter: UserFilter<'a>,
    pub email_contains: Option<&'a str>,
    pub first_name_contains: Option<&'a str>,
    pub last_name_contains: Option<&'a str>,
    pub order_by: Vec<(UserOrderByField, SortOrder)>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &UserSearchParams<'_>,
) -> Result<(Vec<User>, usize)> {
    let mut txn = context.txn();
    if params.filter.matches_nothing() {
        return Ok((vec![], 0));
    }
    let mut query = params.filter.query();
    if let Some(value) = params.email_contains {
        query = query.filter(User::fields().email().like(format!("%{value}%")));
    }
    if let Some(value) = params.first_name_contains {
        query = query.filter(User::fields().first_name().like(format!("%{value}%")));
    }
    if let Some(value) = params.last_name_contains {
        query = query.filter(User::fields().last_name().like(format!("%{value}%")));
    }
    let total_count = query.clone().count().exec(&mut txn).await? as usize;

    query = apply_query_order(query, params);
    if let Some(page_size) = params.page_size {
        query = query.limit(page_size as usize);
        let offset = calculate_offset(params.page, page_size) as usize;
        if offset > 0 {
            query = query.offset(offset);
        }
    }

    let users = query.exec(&mut txn).await?;
    Ok((users, total_count))
}

fn apply_query_order(query: Query<List<User>>, params: &UserSearchParams<'_>) -> Query<List<User>> {
    if !params.order_by.is_empty() {
        return apply_order_parts_to_query(query, &params.order_by);
    }

    apply_order_parts_to_query(query, &[(UserOrderByField::Id, SortOrder::Desc)])
}

fn apply_order_parts_to_query(
    mut query: Query<List<User>>,
    order_by: &[(UserOrderByField, SortOrder)],
) -> Query<List<User>> {
    for (field, order) in order_by {
        query = match (field, order) {
            (UserOrderByField::Id, SortOrder::Asc) => query.order_by(User::fields().id().asc()),
            (UserOrderByField::Id, SortOrder::Desc) => query.order_by(User::fields().id().desc()),
            (UserOrderByField::Email, SortOrder::Asc) => {
                query.order_by(User::fields().email().asc())
            }
            (UserOrderByField::Email, SortOrder::Desc) => {
                query.order_by(User::fields().email().desc())
            }
            (UserOrderByField::FirstName, SortOrder::Asc) => {
                query.order_by(User::fields().first_name().asc())
            }
            (UserOrderByField::FirstName, SortOrder::Desc) => {
                query.order_by(User::fields().first_name().desc())
            }
            (UserOrderByField::LastName, SortOrder::Asc) => {
                query.order_by(User::fields().last_name().asc())
            }
            (UserOrderByField::LastName, SortOrder::Desc) => {
                query.order_by(User::fields().last_name().desc())
            }
            (UserOrderByField::CreatedAt, SortOrder::Asc) => {
                query.order_by(User::fields().created_at().asc())
            }
            (UserOrderByField::CreatedAt, SortOrder::Desc) => {
                query.order_by(User::fields().created_at().desc())
            }
            (UserOrderByField::UpdatedAt, SortOrder::Asc) => {
                query.order_by(User::fields().updated_at().asc())
            }
            (UserOrderByField::UpdatedAt, SortOrder::Desc) => {
                query.order_by(User::fields().updated_at().desc())
            }
        };
    }
    query
}

impl std::fmt::Display for UserOrderByField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Id => write!(f, "id"),
            Self::Email => write!(f, "email"),
            Self::FirstName => write!(f, "first_name"),
            Self::LastName => write!(f, "last_name"),
            Self::CreatedAt => write!(f, "created_at"),
            Self::UpdatedAt => write!(f, "updated_at"),
        }
    }
}

pub async fn find_by_email(context: &Context, email: &str) -> Result<Option<User>> {
    find_one(
        context,
        UserFilter {
            email: Some(email),
            ..Default::default()
        },
    )
    .await
}

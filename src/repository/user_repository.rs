use crate::core::context::Context;
use crate::core::db::filter::FieldFilter;
use crate::core::db::ordering::SortOrder;
use crate::core::db::pagination::calculate_offset;
use crate::model::user::{User, resolve_display_name};
use crate::util::time::now_rfc3339;
use color_eyre::{Result, eyre};
use toasty::stmt::{List, Query};
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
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

/// Partial update for `User`. Outer `Option` tracks whether the field is changed;
/// `Some(None)` clears a nullable column.
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct UserChangeset {
    pub email: Option<String>,
    pub password: Option<String>,
    pub first_name: Option<Option<String>>,
    pub last_name: Option<Option<String>>,
    pub display_name: Option<Option<String>>,
    pub phone: Option<Option<String>>,
    pub avatar: Option<Option<String>>,
    pub role: Option<String>,
    pub email_verified_at: Option<Option<String>>,
    pub google_linked_at: Option<Option<String>>,
    pub disabled_at: Option<Option<String>>,
    pub storage_quota_bytes: Option<Option<i64>>,
}

impl UserChangeset {
    pub fn email(mut self, value: String) -> Self {
        self.email = Some(value);
        self
    }

    pub fn password(mut self, value: String) -> Self {
        self.password = Some(value);
        self
    }

    pub fn first_name(mut self, value: Option<String>) -> Self {
        self.first_name = Some(value);
        self
    }

    pub fn last_name(mut self, value: Option<String>) -> Self {
        self.last_name = Some(value);
        self
    }

    pub fn display_name(mut self, value: Option<String>) -> Self {
        self.display_name = Some(value);
        self
    }

    pub fn phone(mut self, value: Option<String>) -> Self {
        self.phone = Some(value);
        self
    }

    pub fn avatar(mut self, value: Option<String>) -> Self {
        self.avatar = Some(value);
        self
    }

    pub fn role(mut self, value: String) -> Self {
        self.role = Some(value);
        self
    }

    pub fn email_verified_at(mut self, value: Option<String>) -> Self {
        self.email_verified_at = Some(value);
        self
    }

    pub fn google_linked_at(mut self, value: Option<String>) -> Self {
        self.google_linked_at = Some(value);
        self
    }

    pub fn disabled_at(mut self, value: Option<String>) -> Self {
        self.disabled_at = Some(value);
        self
    }

    pub fn storage_quota_bytes(mut self, value: Option<i64>) -> Self {
        self.storage_quota_bytes = Some(value);
        self
    }

    pub fn with_resolved_display_name(self, user: &User) -> Self {
        let name = resolve_display_name(
            self.display_name.as_ref().unwrap_or(&user.display_name),
            self.first_name.as_ref().unwrap_or(&user.first_name),
            self.last_name.as_ref().unwrap_or(&user.last_name),
            self.email.as_deref().unwrap_or(&user.email),
        );
        if self.display_name.is_some() || user.display_name.as_ref() != Some(&name) {
            self.display_name(Some(name))
        } else {
            self
        }
    }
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
    pub ids: Option<&'a [Uuid]>,
    pub email: Option<&'a str>,
    pub first_name: FieldFilter<&'a str>,
    pub last_name: FieldFilter<&'a str>,
    pub role: Option<&'a str>,
    pub email_verified_at: FieldFilter<&'a str>,
    pub google_linked_at: FieldFilter<&'a str>,
    pub disabled_at: FieldFilter<&'a str>,
    pub storage_quota_bytes: FieldFilter<i64>,
    pub order_by: Vec<(UserOrderByField, SortOrder)>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &UserSearchParams<'_>,
) -> Result<(Vec<User>, usize)> {
    let mut txn = context.txn();
    let mut query = Query::<List<User>>::all();
    if let Some(ids) = params.ids {
        query = if ids.is_empty() {
            query.filter(User::fields().id().eq(Uuid::nil()))
        } else {
            query.filter(User::fields().id().in_list(ids.to_vec()))
        };
    }
    if let Some(email) = params.email {
        let pattern = format!("%{email}%");
        query = query.filter(User::fields().email().like(pattern));
    }
    query = params
        .first_name
        .apply_with(query, User::fields().first_name(), |f, v| {
            f.like(format!("%{v}%"))
        });
    query = params
        .last_name
        .apply_with(query, User::fields().last_name(), |f, v| {
            f.like(format!("%{v}%"))
        });
    if let Some(role) = params.role {
        query = query.filter(User::fields().role().eq(role));
    }
    query = params
        .email_verified_at
        .apply_eq(query, User::fields().email_verified_at());
    query = params
        .google_linked_at
        .apply_eq(query, User::fields().google_linked_at());
    query = params
        .disabled_at
        .apply_eq(query, User::fields().disabled_at());
    query = params
        .storage_quota_bytes
        .apply_eq(query, User::fields().storage_quota_bytes());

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

pub async fn count(context: &Context, role: Option<&str>) -> Result<usize> {
    let mut txn = context.txn();
    let mut query = Query::<List<User>>::all();
    if let Some(role) = role {
        query = query.filter(User::fields().role().eq(role));
    }
    Ok(query.count().exec(&mut txn).await? as usize)
}

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<User>> {
    let mut txn = context.txn();
    Ok(User::filter(User::fields().id().eq(id))
        .first()
        .exec(&mut txn)
        .await?)
}

pub async fn find_by_email(context: &Context, email: &str) -> Result<Option<User>> {
    let mut txn = context.txn();
    Ok(User::filter(User::fields().email().eq(email))
        .first()
        .exec(&mut txn)
        .await?)
}

pub async fn create(context: &Context, new: NewUser) -> Result<User> {
    let mut txn = context.txn();

    let now = now_rfc3339();
    let current_user_id = context.user.as_ref().map(|u| u.id);
    let role = if new.role.is_empty() {
        "user".to_string()
    } else {
        new.role
    };
    let display_name = Some(resolve_display_name(
        &new.display_name,
        &new.first_name,
        &new.last_name,
        &new.email,
    ));

    let user = User::create()
        .email(new.email)
        .password(new.password)
        .first_name(new.first_name)
        .last_name(new.last_name)
        .display_name(display_name)
        .phone(new.phone)
        .avatar(new.avatar)
        .role(role)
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

pub async fn update(context: &Context, id: Uuid, changes: UserChangeset) -> Result<User> {
    update_matching(context, id, None, changes)
        .await?
        .ok_or_else(|| eyre::eyre!("User not found"))
}

pub async fn update_if_email_matches(
    context: &Context,
    user: &User,
    changes: UserChangeset,
) -> Result<Option<User>> {
    update_matching(context, user.id, Some(&user.email), changes).await
}

async fn update_matching(
    context: &Context,
    id: Uuid,
    expected_email: Option<&str>,
    changes: UserChangeset,
) -> Result<Option<User>> {
    let mut selection = User::filter(User::fields().id().eq(id));
    if let Some(email) = expected_email {
        selection = selection.filter(User::fields().email().eq(email));
    }
    let mut query = selection
        .clone()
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
    // Toasty's update builder returns (), so reload with the same guard.
    Ok(selection.first().exec(&mut context.txn()).await?)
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

pub async fn delete(context: &Context, user: User) -> Result<()> {
    let mut txn = context.txn();
    user.delete().exec(&mut txn).await?;
    Ok(())
}

pub async fn delete_by_id(context: &Context, id: Uuid) -> Result<()> {
    let mut txn = context.txn();
    // Toasty way to delete by id or find and delete
    if let Some(user) = User::filter(User::fields().id().eq(id))
        .exec(&mut txn)
        .await?
        .into_iter()
        .next()
    {
        user.delete().exec(&mut txn).await?;
    }
    Ok(())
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

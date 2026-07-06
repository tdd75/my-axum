use crate::core::context::Context;
use crate::core::db::filter::{apply_nullable_eq, apply_nullable_with, escape_like};
use crate::core::db::{
    ordering::{SortOrder, apply_order_by},
    pagination::calculate_offset,
};
use crate::model::user::User;
use color_eyre::{Result, eyre::eyre};
use jiff::Timestamp;
use toasty::stmt::{List, Query};
use uuid::Uuid;

// ===== Search =====

#[derive(Default, Clone, Copy)]
pub struct UserFilter<'a> {
    pub ids: Option<&'a [Uuid]>,
    pub email: Option<&'a str>,
    pub password: Option<&'a str>,
    pub first_name: Option<Option<&'a str>>,
    pub last_name: Option<Option<&'a str>>,
    pub display_name: Option<Option<&'a str>>,
    pub phone: Option<Option<&'a str>>,
    pub avatar: Option<Option<&'a str>>,
    pub created_at_from: Option<Timestamp>,
    pub created_at_to: Option<Timestamp>,
    pub updated_at_from: Option<Timestamp>,
    pub updated_at_to: Option<Timestamp>,
    pub created_user_id: Option<Option<Uuid>>,
    pub updated_user_id: Option<Option<Uuid>>,
    pub role: Option<&'a str>,
    pub email_verified_at_from: Option<Timestamp>,
    pub email_verified_at_to: Option<Timestamp>,
    pub google_linked_at_from: Option<Timestamp>,
    pub google_linked_at_to: Option<Timestamp>,
    pub disabled_at_from: Option<Timestamp>,
    pub disabled_at_to: Option<Timestamp>,
    pub storage_quota_bytes: Option<Option<i64>>,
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

#[derive(Default)]
pub struct UserSearchParams<'a> {
    pub filter: UserFilter<'a>,
    pub order_by: Vec<(UserOrderByField, SortOrder)>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
}

pub async fn search(
    context: &Context,
    params: &UserSearchParams<'_>,
) -> Result<(Vec<User>, usize)> {
    let filter = &params.filter;
    if filter.ids == Some(&[]) {
        return Ok((vec![], 0));
    }

    let fields = User::fields();
    let mut query = Query::<List<User>>::all();
    if let Some(ids) = filter.ids {
        query = query.filter(fields.id().in_list(ids.to_vec()));
    }
    if let Some(value) = filter.email {
        query = query.filter(
            fields
                .email()
                .like_with_escape(format!("%{}%", escape_like(value)), '\\'),
        );
    }
    if let Some(value) = filter.password {
        query = query.filter(fields.password().eq(value));
    }
    query = apply_nullable_with(query, fields.first_name(), filter.first_name, |f, value| {
        f.like_with_escape(format!("%{}%", escape_like(value)), '\\')
    });
    query = apply_nullable_with(query, fields.last_name(), filter.last_name, |f, value| {
        f.like_with_escape(format!("%{}%", escape_like(value)), '\\')
    });
    query = apply_nullable_with(
        query,
        fields.display_name(),
        filter.display_name,
        |f, value| f.like_with_escape(format!("%{}%", escape_like(value)), '\\'),
    );
    query = apply_nullable_with(query, fields.phone(), filter.phone, |f, value| {
        f.like_with_escape(format!("%{}%", escape_like(value)), '\\')
    });
    query = apply_nullable_with(query, fields.avatar(), filter.avatar, |f, value| {
        f.like_with_escape(format!("%{}%", escape_like(value)), '\\')
    });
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
    query = apply_nullable_eq(query, fields.created_user_id(), filter.created_user_id);
    query = apply_nullable_eq(query, fields.updated_user_id(), filter.updated_user_id);
    if let Some(value) = filter.role {
        query = query.filter(fields.role().eq(value));
    }
    if let Some(from) = filter.email_verified_at_from {
        query = query.filter(fields.email_verified_at().ge(from));
    }
    if let Some(to) = filter.email_verified_at_to {
        query = query.filter(fields.email_verified_at().le(to));
    }
    if let Some(from) = filter.google_linked_at_from {
        query = query.filter(fields.google_linked_at().ge(from));
    }
    if let Some(to) = filter.google_linked_at_to {
        query = query.filter(fields.google_linked_at().le(to));
    }
    if let Some(from) = filter.disabled_at_from {
        query = query.filter(fields.disabled_at().ge(from));
    }
    if let Some(to) = filter.disabled_at_to {
        query = query.filter(fields.disabled_at().le(to));
    }
    query = apply_nullable_eq(
        query,
        fields.storage_quota_bytes(),
        filter.storage_quota_bytes,
    );

    let mut txn = context.txn();
    let total_count = if let Some(page_size) = params.page_size {
        let total = query.clone().count().exec(&mut txn).await? as usize;
        if total == 0 || page_size == 0 {
            return Ok((vec![], total));
        }
        Some(total)
    } else {
        None
    };

    query = apply_order_by(
        query,
        &params.order_by,
        &[(UserOrderByField::Id, SortOrder::Desc)],
        |field, order| match field {
            UserOrderByField::Id => order.apply(User::fields().id()),
            UserOrderByField::Email => order.apply(User::fields().email()),
            UserOrderByField::FirstName => order.apply(User::fields().first_name()),
            UserOrderByField::LastName => order.apply(User::fields().last_name()),
            UserOrderByField::CreatedAt => order.apply(User::fields().created_at()),
            UserOrderByField::UpdatedAt => order.apply(User::fields().updated_at()),
        },
    );
    if let Some(page_size) = params.page_size {
        query = query.limit(page_size as usize);
        let offset = calculate_offset(params.page, page_size) as usize;
        if offset > 0 {
            query = query.offset(offset);
        }
    }

    let users = query.exec(&mut txn).await?;
    let total = total_count.unwrap_or(users.len());
    Ok((users, total))
}

// ===== Get =====

pub async fn find_by_id(context: &Context, id: Uuid) -> Result<Option<User>> {
    Ok(User::filter(User::fields().id().eq(id))
        .first()
        .exec(&mut context.txn())
        .await?)
}

pub async fn find_by_email(context: &Context, email: &str) -> Result<Option<User>> {
    Ok(User::filter(User::fields().email().eq(email))
        .first()
        .exec(&mut context.txn())
        .await?)
}

// ===== Create =====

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
    pub email_verified_at: Option<Timestamp>,
    pub google_linked_at: Option<Timestamp>,
    pub disabled_at: Option<Timestamp>,
    pub storage_quota_bytes: Option<i64>,
}

pub async fn create(context: &Context, new: NewUser) -> Result<User> {
    let mut created = bulk_create(context, vec![new]).await?;
    created.pop().ok_or_else(|| eyre!("User not created"))
}

pub async fn bulk_create(context: &Context, items: Vec<NewUser>) -> Result<Vec<User>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let now = Timestamp::now();
    let current_user_id = context.user.as_ref().map(|u| u.id);
    let mut batch = User::create_many();
    for new in items {
        batch = batch.item(
            User::create()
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
                .created_at(Some(now))
                .updated_at(Some(now))
                .created_user_id(current_user_id)
                .updated_user_id(current_user_id),
        );
    }
    Ok(batch.exec(&mut context.txn()).await?)
}

// ===== Update =====

#[derive(Default)]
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
    pub email_verified_at: Option<Option<Timestamp>>,
    pub google_linked_at: Option<Option<Timestamp>>,
    pub disabled_at: Option<Option<Timestamp>>,
    pub storage_quota_bytes: Option<Option<i64>>,
}

pub async fn update(context: &Context, id: Uuid, changeset: UserChangeset) -> Result<User> {
    bulk_update(context, &[id], changeset).await?;
    find_by_id(context, id)
        .await?
        .ok_or_else(|| eyre!("User not found"))
}

pub async fn bulk_update(context: &Context, ids: &[Uuid], changeset: UserChangeset) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let query = Query::<List<User>>::all().filter(User::fields().id().in_list(ids.to_vec()));
    exec_update(context, query, changeset).await
}

pub async fn update_by_id_and_email(
    context: &Context,
    id: Uuid,
    email: &str,
    changeset: UserChangeset,
) -> Result<Option<User>> {
    let query = Query::<List<User>>::all()
        .filter(User::fields().id().eq(id))
        .filter(User::fields().email().eq(email));
    exec_update(context, query.clone(), changeset).await?;
    Ok(query.first().exec(&mut context.txn()).await?)
}

async fn exec_update(
    context: &Context,
    query: Query<List<User>>,
    changeset: UserChangeset,
) -> Result<()> {
    let mut query = <User as toasty::schema::Model>::wrap_query(query)
        .update()
        .updated_at(Some(Timestamp::now()))
        .updated_user_id(context.user.as_ref().map(|u| u.id));
    if let Some(value) = changeset.email {
        query = query.email(value);
    }
    if let Some(value) = changeset.password {
        query = query.password(value);
    }
    if let Some(value) = changeset.first_name {
        query = query.first_name(value);
    }
    if let Some(value) = changeset.last_name {
        query = query.last_name(value);
    }
    if let Some(value) = changeset.display_name {
        query = query.display_name(value);
    }
    if let Some(value) = changeset.phone {
        query = query.phone(value);
    }
    if let Some(value) = changeset.avatar {
        query = query.avatar(value);
    }
    if let Some(value) = changeset.role {
        query = query.role(value);
    }
    if let Some(value) = changeset.email_verified_at {
        query = query.email_verified_at(value);
    }
    if let Some(value) = changeset.google_linked_at {
        query = query.google_linked_at(value);
    }
    if let Some(value) = changeset.disabled_at {
        query = query.disabled_at(value);
    }
    if let Some(value) = changeset.storage_quota_bytes {
        query = query.storage_quota_bytes(value);
    }
    query.exec(&mut context.txn()).await?;
    Ok(())
}

// ===== Delete =====

pub async fn delete(context: &Context, row: User) -> Result<()> {
    row.delete().exec(&mut context.txn()).await?;
    Ok(())
}

pub async fn bulk_delete(context: &Context, ids: &[Uuid]) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    Query::<List<User>>::all()
        .filter(User::fields().id().in_list(ids.to_vec()))
        .delete()
        .exec(&mut context.txn())
        .await?;
    Ok(())
}

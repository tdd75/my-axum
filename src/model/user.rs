use jiff::Timestamp;
use toasty::Model;
use uuid::Uuid;

#[derive(Debug, Model, Clone, Default)]
pub struct User {
    #[key]
    #[auto]
    pub id: Uuid,

    #[unique]
    pub email: String,

    pub password: String,

    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// Falls back to the full name, then the email's local part, when unset.
    pub display_name: Option<String>,
    pub phone: Option<String>,
    pub avatar: Option<String>,

    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,

    pub created_user_id: Option<Uuid>,
    pub updated_user_id: Option<Uuid>,

    pub role: String,

    pub email_verified_at: Option<Timestamp>,

    pub google_linked_at: Option<Timestamp>,

    /// Set while an admin has locked the account.
    pub disabled_at: Option<Timestamp>,

    /// Overrides the default file quota when set.
    pub storage_quota_bytes: Option<i64>,

    #[has_many(pair = user)]
    pub password_reset_tokens:
        toasty::Deferred<Vec<crate::model::auth::password_reset_token::PasswordResetToken>>,

    #[has_many(pair = user)]
    pub refresh_tokens: toasty::Deferred<Vec<crate::model::auth::refresh_token::RefreshToken>>,
}

impl User {
    /// The stored display name, else the full name, else the email's local part.
    pub fn resolved_display_name(&self) -> String {
        resolve_display_name(
            &self.display_name,
            &self.first_name,
            &self.last_name,
            &self.email,
        )
    }
}

pub(crate) fn resolve_display_name(
    display: &Option<String>,
    first: &Option<String>,
    last: &Option<String>,
    email: &str,
) -> String {
    let set = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    if let Some(name) = set(display) {
        return name;
    }
    let full = [set(first), set(last)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if !full.is_empty() {
        return full;
    }
    email.split('@').next().unwrap_or_default().to_string()
}

pub fn test_default() -> User {
    User::default()
}

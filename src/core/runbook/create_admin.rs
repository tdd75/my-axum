use async_trait::async_trait;
use uuid::Uuid;

use crate::{
    config::setting::Setting,
    constant::ROLE_ADMIN,
    core::context::Context,
    model::user::User,
    repository::user_repository,
    service::{auth::session_service, user_service},
    util::{auth::password, time::now_rfc3339},
};

use super::{
    Runbook, RunbookArg, RunbookArgKind, RunbookError, RunbookExecutionResult, RunbookMetadata,
};

const RUNBOOK_NAME: &str = "create-admin";
const ARGS: &[RunbookArg] = &[
    RunbookArg {
        flag: "--email",
        label: "Admin email",
        placeholder: None,
        required: true,
        default: Some("admin@example.com"),
        kind: RunbookArgKind::UserEmail,
    },
    RunbookArg {
        flag: "--password",
        label: "Password (leave blank to claim via Google or forgot password)",
        placeholder: Some("min 8 chars, upper, lower, digit, symbol"),
        required: false,
        default: None,
        kind: RunbookArgKind::Secret,
    },
];

pub struct CreateAdmin;

#[async_trait]
impl Runbook for CreateAdmin {
    fn metadata(&self) -> RunbookMetadata {
        RunbookMetadata {
            name: RUNBOOK_NAME,
            description: "Create or promote an admin account by email",
            usage: "runbook run create-admin --email admin@example.com [--password <password>]",
            args: ARGS,
            dangerous: false,
        }
    }

    async fn run(
        &self,
        _setting: &Setting,
        context: &Context,
        args: &[String],
    ) -> Result<RunbookExecutionResult, RunbookError> {
        let parsed = parse_args(args)?;
        let email = user_service::normalize_email(&parsed.email);
        if email.is_empty() {
            return Err(RunbookError::bad_request("Missing value for --email"));
        }
        user_service::validate_email_format(&email, &context.locale)
            .map_err(|_| RunbookError::bad_request("--email must be a valid email address"))?;

        let hashed_password = match parsed.password {
            Some(raw_password) => {
                password::validate_password_strength(&raw_password)
                    .map_err(|e| RunbookError::bad_request(e.to_string()))?;
                Some(
                    password::hash_password_string(&raw_password)
                        .await
                        .map_err(RunbookError::internal_error)?,
                )
            }
            None => None,
        };

        let message = create_or_promote_admin(context, &email, hashed_password).await?;
        Ok(RunbookExecutionResult::new(RUNBOOK_NAME, message))
    }
}

struct ParsedArgs {
    email: String,
    password: Option<String>,
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, RunbookError> {
    let mut email = None;
    let mut password = None;
    let mut iter = args.iter();

    while let Some(arg) = iter.next() {
        if arg == "--email" {
            let value = iter
                .next()
                .ok_or_else(|| RunbookError::bad_request("Missing value for --email"))?;
            if email.replace(value.clone()).is_some() {
                return Err(RunbookError::bad_request("Duplicate --email argument"));
            }
        } else if let Some(value) = arg.strip_prefix("--email=") {
            if email.replace(value.to_string()).is_some() {
                return Err(RunbookError::bad_request("Duplicate --email argument"));
            }
        } else if arg == "--password" {
            let value = iter
                .next()
                .ok_or_else(|| RunbookError::bad_request("Missing value for --password"))?;
            if password.replace(value.clone()).is_some() {
                return Err(RunbookError::bad_request("Duplicate --password argument"));
            }
        } else if let Some(value) = arg.strip_prefix("--password=") {
            if password.replace(value.to_string()).is_some() {
                return Err(RunbookError::bad_request("Duplicate --password argument"));
            }
        } else {
            return Err(RunbookError::bad_request(
                "Usage: runbook run create-admin --email <admin@example.com> [--password <password>]",
            ));
        }
    }

    let email = email.ok_or_else(|| {
        RunbookError::bad_request("Missing required argument: --email <admin@example.com>")
    })?;

    Ok(ParsedArgs { email, password })
}

async fn create_or_promote_admin(
    context: &Context,
    email: &str,
    hashed_password: Option<String>,
) -> Result<String, RunbookError> {
    if let Some(mut existing) = user_service::find_by_email(context, email)
        .await
        .map_err(|e| RunbookError::internal_error(e.message))?
    {
        if existing.role == ROLE_ADMIN {
            if hashed_password.is_some() {
                return Err(RunbookError::bad_request(format!(
                    "User '{email}' is already an admin; use change-password to update its password"
                )));
            }
            return Ok(format!("User '{email}' is already an admin"));
        }
        if existing.email_verified_at.is_some() {
            existing.role = ROLE_ADMIN.to_string();
            let updated_password = hashed_password.is_some();
            if let Some(hash) = hashed_password {
                existing.password = hash;
            }
            let user_id = existing.id;
            user_repository::update(context, existing)
                .await
                .map_err(RunbookError::internal_error)?;
            if updated_password {
                session_service::revoke_sessions(context, user_id)
                    .await
                    .map_err(|e| RunbookError::internal_error(e.message))?;
            }
            return Ok(format!("Promoted existing user '{email}' to admin"));
        }
        // Anyone could have registered this email unverified with their own password; start clean.
        user_service::delete_user(context, existing.id)
            .await
            .map_err(|e| RunbookError::internal_error(e.message))?;
    }

    let (password, email_verified_at, message) = match hashed_password {
        Some(hash) => (
            hash,
            Some(now_rfc3339()),
            format!("Created admin account for '{email}'."),
        ),
        None => (
            String::new(),
            None,
            format!(
                "Created admin account for '{email}'. Sign in with Google or reset the password to claim it."
            ),
        ),
    };

    let admin = User {
        id: Uuid::nil(),
        email: email.to_string(),
        password,
        role: ROLE_ADMIN.to_string(),
        email_verified_at,
        google_linked_at: None,
        disabled_at: None,
        storage_quota_bytes: None,
        first_name: None,
        last_name: None,
        display_name: None,
        phone: None,
        avatar: None,
        created_at: None,
        updated_at: None,
        created_user_id: None,
        updated_user_id: None,
        password_reset_tokens: toasty::Deferred::default(),
        refresh_tokens: toasty::Deferred::default(),
    };
    user_repository::create(context, admin)
        .await
        .map_err(RunbookError::internal_error)?;

    Ok(message)
}

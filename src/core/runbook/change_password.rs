use crate::repository::user_repository::UserChangeset;
use async_trait::async_trait;

use crate::{
    config::setting::Setting,
    core::context::Context,
    repository::user_repository,
    service::{auth::session_service, user_service},
    util::auth::password,
};

use super::{
    Runbook, RunbookArg, RunbookArgKind, RunbookError, RunbookExecutionResult, RunbookMetadata,
};

const RUNBOOK_NAME: &str = "change-password";
const ARGS: &[RunbookArg] = &[
    RunbookArg {
        flag: "--email",
        label: "User email",
        placeholder: Some("user@example.com"),
        required: true,
        default: None,
        kind: RunbookArgKind::ExistingUserEmail,
    },
    RunbookArg {
        flag: "--password",
        label: "New password",
        placeholder: Some("min 8 chars, lower, digit, symbol"),
        required: true,
        default: None,
        kind: RunbookArgKind::Secret,
    },
];

pub struct ChangePassword;

#[async_trait]
impl Runbook for ChangePassword {
    fn metadata(&self) -> RunbookMetadata {
        RunbookMetadata {
            name: RUNBOOK_NAME,
            description: "Set a new password for a user by email and sign out existing sessions",
            usage: "runbook run change-password --email user@example.com --password <new-password>",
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
        password::validate_password_strength(&parsed.password)
            .map_err(|e| RunbookError::bad_request(e.to_string()))?;

        change_password(context, &email, &parsed.password).await
    }
}

struct ParsedArgs {
    email: String,
    password: String,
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
                "Usage: runbook run change-password --email <user@example.com> --password <new-password>",
            ));
        }
    }

    let email = email.ok_or_else(|| {
        RunbookError::bad_request("Missing required argument: --email <user@example.com>")
    })?;
    let password = password.ok_or_else(|| {
        RunbookError::bad_request("Missing required argument: --password <new-password>")
    })?;

    Ok(ParsedArgs { email, password })
}

async fn change_password(
    context: &Context,
    email: &str,
    new_password: &str,
) -> Result<RunbookExecutionResult, RunbookError> {
    let user = user_service::find_by_email(context, email)
        .await
        .map_err(|e| RunbookError::internal_error(e.message))?
        .ok_or_else(|| RunbookError::not_found(format!("User not found for email: {email}")))?;

    let hash = password::hash_password_string(new_password)
        .await
        .map_err(RunbookError::internal_error)?;
    let changeset = UserChangeset {
        password: Some(hash),
        email_verified_at: user
            .email_verified_at
            .is_none()
            .then(|| Some(jiff::Timestamp::now())),
        ..Default::default()
    };
    let user_id = user.id;
    user_repository::update(context, user.id, changeset)
        .await
        .map_err(RunbookError::internal_error)?;
    session_service::revoke_sessions(context, user_id)
        .await
        .map_err(|e| RunbookError::internal_error(e.message))?;

    Ok(RunbookExecutionResult::new(
        RUNBOOK_NAME,
        format!("Updated password and revoked sessions for '{email}'"),
    ))
}

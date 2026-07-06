use async_trait::async_trait;
use axum::http::StatusCode;

use crate::{config::setting::Setting, core::context::Context};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunbookArgKind {
    Text,
    Secret,
    /// Picks an existing user's email from the database.
    ExistingUserEmail,
    /// Picks an existing user's email or enters a new email.
    UserEmail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunbookArg {
    pub flag: &'static str,
    pub label: &'static str,
    pub placeholder: Option<&'static str>,
    pub required: bool,
    pub default: Option<&'static str>,
    pub kind: RunbookArgKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunbookMetadata {
    pub name: &'static str,
    pub description: &'static str,
    pub usage: &'static str,
    pub args: &'static [RunbookArg],
    pub dangerous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunbookExecutionResult {
    pub name: &'static str,
    pub message: String,
}

impl RunbookExecutionResult {
    pub fn new(name: &'static str, message: impl Into<String>) -> Self {
        Self {
            name,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RunbookError {
    pub status: StatusCode,
    pub message: String,
}

impl RunbookError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, message)
    }

    pub fn internal_error(err: impl std::fmt::Display) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Internal Server Error: {}", err),
        )
    }
}

impl std::fmt::Display for RunbookError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{}> {}", self.status.as_u16(), self.message)
    }
}

impl std::error::Error for RunbookError {}

#[async_trait]
pub trait Runbook: Send + Sync {
    fn metadata(&self) -> RunbookMetadata;
    async fn run(
        &self,
        setting: &Setting,
        context: &Context,
        args: &[String],
    ) -> Result<RunbookExecutionResult, RunbookError>;
}

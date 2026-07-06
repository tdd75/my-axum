use toasty::Db;

use crate::{
    config::setting::Setting,
    core::{
        context::Context,
        db::{connection::get_db, instrumented::InstrumentedDb, ordering::SortOrder},
    },
    repository::user_repository::{self, UserOrderByField, UserSearchParams},
};

use super::{
    Runbook, RunbookError, RunbookExecutionResult, RunbookMetadata,
    benchmark_data::{BenchCleanup, BenchSeed},
    change_password::ChangePassword,
    create_admin::CreateAdmin,
    database_backup::{BackupDatabase, ListBackups, RestoreDatabase},
    delete_refresh_tokens_by_email::DeleteRefreshTokensByEmail,
    generate_thumbnails::GenerateThumbnails,
};

fn all() -> Vec<Box<dyn Runbook>> {
    vec![
        Box::new(CreateAdmin),
        Box::new(ChangePassword),
        Box::new(DeleteRefreshTokensByEmail),
        Box::new(GenerateThumbnails),
        Box::new(BackupDatabase),
        Box::new(RestoreDatabase),
        Box::new(ListBackups),
        Box::new(BenchSeed),
        Box::new(BenchCleanup),
    ]
}

pub fn list() -> Vec<RunbookMetadata> {
    let mut runbooks: Vec<RunbookMetadata> = all()
        .into_iter()
        .map(|runbook| runbook.metadata())
        .collect();
    runbooks.sort_by_key(|runbook| runbook.name);
    runbooks
}

/// Opens a database connection pool for interactive runbook sessions to reuse.
pub async fn connect_db(setting: &Setting) -> Result<Db, RunbookError> {
    get_db(setting).await.map_err(RunbookError::internal_error)
}

/// Searches up to `limit` `(email, role)` pairs matching `query` (case-insensitive substring),
/// returning the page and total matching count.
pub async fn search_users_with_db(
    db: Db,
    query: &str,
    limit: u64,
) -> Result<(Vec<(String, String)>, usize), RunbookError> {
    let txn = InstrumentedDb::from(db)
        .begin_transaction()
        .await
        .map_err(RunbookError::internal_error)?;
    let context = Context::builder(txn).build();
    let normalized = query.trim().to_lowercase();
    let result = user_repository::search(
        &context,
        &UserSearchParams {
            filter: user_repository::UserFilter {
                email: (!normalized.is_empty()).then_some(normalized.as_str()),
                ..Default::default()
            },
            order_by: vec![(UserOrderByField::Email, SortOrder::Asc)],
            page: Some(1),
            page_size: Some(limit),
        },
    )
    .await
    .map_err(RunbookError::internal_error);
    let _ = context.rollback().await;
    let (users, total) = result?;
    Ok((
        users
            .into_iter()
            .map(|user| (user.email, user.role))
            .collect(),
        total,
    ))
}

pub async fn run(
    setting: &Setting,
    name: &str,
    args: &[String],
) -> Result<RunbookExecutionResult, RunbookError> {
    let db = get_db(setting)
        .await
        .map_err(RunbookError::internal_error)?;
    run_with_db(setting, db, name, args).await
}

pub async fn run_with_db(
    setting: &Setting,
    db: Db,
    name: &str,
    args: &[String],
) -> Result<RunbookExecutionResult, RunbookError> {
    let txn = InstrumentedDb::from(db)
        .begin_transaction()
        .await
        .map_err(RunbookError::internal_error)?;
    let context = Context::builder(txn).build();

    let result = run_with_context(setting, &context, name, args).await;

    match result {
        Ok(result) => {
            context
                .commit()
                .await
                .map_err(RunbookError::internal_error)?;
            Ok(result)
        }
        Err(error) => {
            if let Err(rollback_error) = context.rollback().await {
                tracing::error!(error = %rollback_error, "Runbook transaction rollback error");
            }
            Err(error)
        }
    }
}

pub async fn run_with_context(
    setting: &Setting,
    context: &Context,
    name: &str,
    args: &[String],
) -> Result<RunbookExecutionResult, RunbookError> {
    let runbook = all()
        .into_iter()
        .find(|runbook| runbook.metadata().name == name)
        .ok_or_else(|| RunbookError::not_found(format!("Unknown runbook: {name}")))?;

    runbook.run(setting, context, args).await
}

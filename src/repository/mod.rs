//! Database operations shared by all repositories.
//!
//! - `create(context, NewXxx)` inserts one row.
//! - `find_by_id`, `find_one`, `find_many`, `count` and `search` read rows.
//! - `update(context, id, XxxChangeset)` reloads the row. `apply_changes` skips the reload.
//! - `delete(context, row)` and `delete_by_id(context, id)` delete one row.
//! - `update_many` and `delete_many` take an `XxxFilter` with explicit IDs.
//!
//! Each filter combines its predicates with AND. Search adds pagination and,
//! where supported, substring matching and custom ordering. The repository
//! modules define the available columns and the default order.

#[macro_use]
mod operations;

pub mod auth;
pub mod drive_account_repository;
pub mod feedback_repository;
pub mod folder_repository;
pub mod system_config_repository;
pub mod upload_repository;
pub mod user_repository;

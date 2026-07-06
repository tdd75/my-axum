//! Database operations shared by all repositories.
//!
//! - `search` and `find_by_id` read rows. `search` skips the count query when
//!   `page_size` is `None`, and skips loading rows when `page_size` is `Some(0)`
//!   (count-only).
//! - `create(context, NewXxx)` inserts one row; `bulk_create(context, Vec<NewXxx>)`
//!   inserts multiple rows in one statement (no-op when empty).
//! - `update(context, id, XxxChangeset)` updates one row and reloads it.
//! - `delete(context, row)` deletes one row.
//! - `bulk_update(context, ids, XxxChangeset)` and `bulk_delete(context, ids)`
//!   operate on explicit IDs (no-op when `ids` is empty).
//!
//! Predicates combine with AND. `XxxFilter` matches free text by literal
//! substring and enum values, keys and credentials by equality. Dedicated
//! `*_by_*` functions match their columns by equality. The total returned by
//! `search` uses the same predicates as its page of rows.
//! Date and datetime bounds are inclusive (`*_from` / `*_to`). Set both to the
//! same value for an exact match. Nullable scalar columns use `Option<Option<T>>`:
//! `None` leaves the column unfiltered, `Some(None)` matches `IS NULL`, and
//! `Some(Some(value))` matches `value`.

pub mod auth;
pub mod drive_account_repository;
pub mod feedback_repository;
pub mod folder_repository;
pub mod system_config_repository;
pub mod upload_repository;
pub mod user_repository;

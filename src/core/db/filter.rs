use toasty::stmt::{Expr, IntoExpr, List, Path, Query};

/// Applies an equality or `IS NULL` filter to a nullable Toasty column.
///
/// `None` leaves the column unfiltered, `Some(None)` matches `IS NULL`,
/// and `Some(Some(value))` matches `= value`.
pub(crate) fn apply_nullable_eq<M, U, T>(
    query: Query<List<M>>,
    field: Path<M, Option<U>>,
    filter: Option<Option<T>>,
) -> Query<List<M>>
where
    T: IntoExpr<Option<U>>,
{
    match filter {
        None => query,
        Some(None) => query.filter(field.is_none()),
        Some(Some(value)) => query.filter(field.eq(value)),
    }
}

/// Applies a custom value predicate alongside `None` (unfiltered) and `Some(None)` (`IS NULL`).
pub(crate) fn apply_nullable_with<M, U, T>(
    query: Query<List<M>>,
    field: Path<M, Option<U>>,
    filter: Option<Option<T>>,
    predicate: impl FnOnce(Path<M, Option<U>>, T) -> Expr<bool>,
) -> Query<List<M>> {
    match filter {
        None => query,
        Some(None) => query.filter(field.is_none()),
        Some(Some(value)) => query.filter(predicate(field, value)),
    }
}

pub(crate) fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

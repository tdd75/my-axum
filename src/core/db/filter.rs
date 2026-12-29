use toasty::stmt::{Expr, IntoExpr, List, Path, Query};

/// Filter for a nullable column in repository search queries.
///
/// Distinguishes leaving the column unfiltered (`Any`), matching `IS NULL`,
/// matching `IS NOT NULL`, and matching a specific value (`Value`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FieldFilter<T> {
    #[default]
    Any,
    IsNull,
    IsNotNull,
    Value(T),
}

impl<T> FieldFilter<T> {
    /// Converts `Option<Option<T>>`: `None` -> `Any`, `Some(None)` -> `IsNull`,
    /// `Some(Some(v))` -> `Value(v)`.
    pub fn from_optional(value: Option<Option<T>>) -> Self {
        match value {
            None => Self::Any,
            Some(None) => Self::IsNull,
            Some(Some(v)) => Self::Value(v),
        }
    }

    /// Applies an equality or nullability filter to a nullable Toasty column.
    pub fn apply_eq<M, U>(&self, query: Query<List<M>>, field: Path<M, Option<U>>) -> Query<List<M>>
    where
        T: Clone + IntoExpr<Option<U>>,
    {
        match self {
            Self::Any => query,
            Self::IsNull => query.filter(field.is_none()),
            Self::IsNotNull => query.filter(field.is_some()),
            Self::Value(value) => query.filter(field.eq(value.clone())),
        }
    }

    /// Applies a custom value predicate alongside `Any`, `IsNull`, and `IsNotNull`.
    pub fn apply_with<M, U>(
        &self,
        query: Query<List<M>>,
        field: Path<M, Option<U>>,
        predicate: impl FnOnce(Path<M, Option<U>>, &T) -> Expr<bool>,
    ) -> Query<List<M>> {
        match self {
            Self::Any => query,
            Self::IsNull => query.filter(field.is_none()),
            Self::IsNotNull => query.filter(field.is_some()),
            Self::Value(value) => query.filter(predicate(field, value)),
        }
    }
}

impl<T> From<Option<T>> for FieldFilter<T> {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(v) => Self::Value(v),
            None => Self::Any,
        }
    }
}

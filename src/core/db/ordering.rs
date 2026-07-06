use serde::{Deserialize, Serialize};
use toasty::stmt::{List, OrderByExpr, Path, Query};
use utoipa::ToSchema;

/// Generic sort order enum
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema, Default)]
pub enum SortOrder {
    #[serde(rename = "asc")]
    #[default]
    Asc,
    #[serde(rename = "desc")]
    Desc,
}

impl SortOrder {
    pub fn apply<M, T>(&self, field: Path<M, T>) -> OrderByExpr {
        match self {
            Self::Asc => field.asc(),
            Self::Desc => field.desc(),
        }
    }
}

/// Applies `order_by` entries (or `fallback` when empty) to a Toasty query.
pub fn apply_order_by<M, F>(
    mut query: Query<List<M>>,
    order_by: &[(F, SortOrder)],
    fallback: &[(F, SortOrder)],
    to_expr: impl Fn(&F, &SortOrder) -> OrderByExpr,
) -> Query<List<M>> {
    let entries = if order_by.is_empty() {
        fallback
    } else {
        order_by
    };
    for (field, order) in entries {
        query = query.order_by(to_expr(field, order));
    }
    query
}

/// Parse a comma-separated order expression using a caller-provided field whitelist.
///
/// A `+` prefix means ascending, `-` means descending, and no prefix defaults
/// to ascending. Empty and unsupported fields are ignored.
pub fn parse_order_by<T>(
    order_by: Option<&str>,
    parse_field: impl Fn(&str) -> Option<T>,
) -> Vec<(T, SortOrder)> {
    order_by
        .into_iter()
        .flat_map(|value| value.split(','))
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }

            let (order, field) = if let Some(field) = part.strip_prefix('+') {
                (SortOrder::Asc, field)
            } else if let Some(field) = part.strip_prefix('-') {
                (SortOrder::Desc, field)
            } else {
                (SortOrder::Asc, part)
            };

            parse_field(field).map(|field| (field, order))
        })
        .collect()
}

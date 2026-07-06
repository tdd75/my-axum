use my_axum::core::db::ordering::{SortOrder, parse_order_by};

#[derive(Clone, Debug, PartialEq)]
enum TestField {
    Id,
    CreatedAt,
}

fn parse_test_field(value: &str) -> Option<TestField> {
    match value {
        "id" => Some(TestField::Id),
        "created_at" => Some(TestField::CreatedAt),
        _ => None,
    }
}

#[test]
fn test_parse_order_by_and_default_direction() {
    let order_by = parse_order_by(Some(" +created_at, -id, unknown, ,id "), parse_test_field);
    assert_eq!(
        order_by,
        vec![
            (TestField::CreatedAt, SortOrder::Asc),
            (TestField::Id, SortOrder::Desc),
            (TestField::Id, SortOrder::Asc),
        ]
    );
    assert!(parse_order_by(None, parse_test_field).is_empty());
    assert!(matches!(SortOrder::default(), SortOrder::Asc));
}

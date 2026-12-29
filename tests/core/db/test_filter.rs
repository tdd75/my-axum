use my_axum::core::db::filter::FieldFilter;

#[test]
fn converts_optional_values_into_field_filter() {
    assert_eq!(FieldFilter::<i64>::default(), FieldFilter::Any);
    assert_eq!(FieldFilter::from(None::<i64>), FieldFilter::Any);
    assert_eq!(FieldFilter::from(Some(42)), FieldFilter::Value(42));
    assert_eq!(
        FieldFilter::from_optional(None::<Option<i64>>),
        FieldFilter::Any
    );
    assert_eq!(
        FieldFilter::from_optional(Some(None::<i64>)),
        FieldFilter::IsNull
    );
    assert_eq!(
        FieldFilter::from_optional(Some(Some(7))),
        FieldFilter::Value(7)
    );
}

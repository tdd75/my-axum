use my_axum::core::db::pagination::{calculate_offset, clamp_page_size};

#[test]
fn test_pagination_offset_and_clamping() {
    assert_eq!(calculate_offset(None, 10), 0);
    assert_eq!(calculate_offset(Some(0), 10), 0);
    assert_eq!(calculate_offset(Some(1), 10), 0);
    assert_eq!(calculate_offset(Some(2), 10), 10);
    assert_eq!(calculate_offset(Some(3), 25), 50);

    assert_eq!(clamp_page_size(Some(50), Some(20)), Some(20));
    assert_eq!(clamp_page_size(Some(10), Some(20)), Some(10));
    assert_eq!(clamp_page_size(Some(50), None), Some(50));
    assert_eq!(clamp_page_size(None, Some(20)), None);
}

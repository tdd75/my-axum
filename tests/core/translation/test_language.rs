use my_axum::core::translation::language::Language;

#[test]
fn test_language_accept_header_and_locale() {
    assert!(matches!(
        Language::from_accept_language("vi-VN,vi;q=0.9,en;q=0.8"),
        Language::Vietnamese
    ));
    assert!(matches!(
        Language::from_accept_language("en-US,en;q=0.9,vi;q=0.8"),
        Language::English
    ));
    assert!(matches!(
        Language::from_accept_language("fr,de"),
        Language::English
    ));
    assert!(matches!(
        Language::from_accept_language(""),
        Language::English
    ));
    assert_eq!(
        (
            Language::English.to_locale(),
            Language::Vietnamese.to_locale()
        ),
        ("en", "vi")
    );
}

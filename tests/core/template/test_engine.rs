use my_axum::core::template::engine::{EmailMessage, greeting, render_email};

#[test]
fn test_email_template_rendering_and_greetings() {
    let html = render_email(
        "en",
        &EmailMessage {
            subject: "Subject".into(),
            greeting: greeting("en", Some("Duy")),
            body: "Body text".into(),
            code: Some("123456".into()),
            button: Some("Open".into()),
            link: Some("https://example.com/?a=1".into()),
            footer: "Footer".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        html.contains("Hi Duy,")
            && html.contains("123456")
            && html.contains("example.com")
            && html.contains("Footer")
    );

    let empty = render_email("vi", &EmailMessage::default()).unwrap();
    assert!(!empty.contains("<a ") && !empty.contains("letter-spacing"));

    assert_eq!(greeting("vi", None), "Chào bạn,");
    assert_eq!(greeting("en", Some("  ")), "Hi,");
}

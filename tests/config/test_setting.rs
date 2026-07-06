use my_axum::config::setting::{
    MailProvider, MessageBrokerType, MessageType, MessagingSetting, Setting,
};

fn sample_messaging_setting(message_broker: Option<MessageBrokerType>) -> MessagingSetting {
    MessagingSetting {
        message_broker,
        worker_pool_size: 10,
        redis_url: "redis://localhost:6379".to_string(),
        redis_channels: "channel1,channel2".to_string(),
        redis_default_channel: "channel1".to_string(),
    }
}

#[test]
fn test_setting_defaults_brokers_and_mailers() {
    let mut setting = Setting::new();
    assert!(!setting.app_host.is_empty());
    assert!(setting.app_port > 0);
    assert!(!setting.database_url.is_empty());
    assert!(!setting.jwt_secret.is_empty());
    assert!(setting.page_size_limit.is_none() || setting.page_size_limit.unwrap() > 0);

    let cloned = setting.clone();
    assert_eq!(setting.app_host, cloned.app_host);
    assert_eq!(setting.database_url, cloned.database_url);
    assert_eq!(setting.echo_sql, cloned.echo_sql);

    assert_eq!(MessageType::default_str(), "tasks");
    assert_eq!(MessageType::all_as_string(), "events,tasks,emails");

    assert!(
        sample_messaging_setting(Some(MessageBrokerType::Redis))
            .to_consumer_config()
            .is_ok()
    );
    assert!(sample_messaging_setting(None).to_consumer_config().is_err());
    assert!(
        sample_messaging_setting(Some(MessageBrokerType::Redis))
            .to_producer_config()
            .is_some()
    );
    assert!(
        sample_messaging_setting(None)
            .to_producer_config()
            .is_none()
    );

    setting.smtp_user = None;
    setting.smtp_password = None;
    assert!(
        setting
            .get_smtp_client()
            .unwrap_err()
            .to_string()
            .contains("SMTP_USER or SMTP_PASSWORD is not set in environment")
    );

    setting.mail_provider = MailProvider::Resend;
    setting.resend_api_key = None;
    setting.resend_from = None;
    assert!(setting.get_mailer().is_err());

    setting.resend_api_key = Some("re_test".to_string());
    setting.resend_from = Some("no-reply@example.com".to_string());
    assert!(setting.get_mailer().is_ok());

    setting.mail_provider = MailProvider::Smtp;
    setting.smtp_host = "localhost".to_string();
    setting.smtp_port = 1025;
    setting.smtp_tls = false;
    setting.smtp_user = Some("test@localhost".to_string());
    setting.smtp_password = Some("password".to_string());
    assert!(setting.get_smtp_client().is_ok());
    assert!(setting.get_mailer().is_ok());
}

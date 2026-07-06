use my_axum::util::mail::smtp::{SmtpClient, SmtpConfig};
use std::time::Duration;

#[test]
fn builds_common_configs() {
    let gmail = SmtpConfig::gmail("user@gmail.com".to_string(), "password".to_string());
    assert_eq!(gmail.host, "smtp.gmail.com");
    assert_eq!(gmail.port, 587);
    assert!(gmail.use_tls);

    let localhost = SmtpConfig::localhost(1025);
    assert_eq!(localhost.host, "localhost");
    assert_eq!(localhost.port, 1025);
    assert!(!localhost.use_tls);
}

#[test]
fn creates_client_from_params() {
    let client = SmtpClient::from_params(
        "localhost".to_string(),
        1025,
        "test@localhost".to_string(),
        "password".to_string(),
        false,
    );

    assert!(client.is_ok());
}

#[tokio::test]
async fn test_send_text_mail_rejects_invalid_recipient_before_network() {
    let client = SmtpClient::new(SmtpConfig::localhost(1025)).unwrap();

    let error = client
        .send_text_mail("not-an-email", "Subject", "body".to_string())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Invalid recipient email"));
}

#[tokio::test]
async fn test_send_text_mail_rejects_invalid_sender_before_network() {
    let client = SmtpClient::new(SmtpConfig::new(
        "localhost".to_string(),
        1025,
        "not-an-email".to_string(),
        "password".to_string(),
        false,
    ))
    .unwrap();

    let error = client
        .send_text_mail("user@example.com", "Subject", "body".to_string())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Invalid sender email"));
}

#[tokio::test]
async fn test_send_html_mail_rejects_invalid_sender_before_network() {
    let client = SmtpClient::new(SmtpConfig::new(
        "localhost".to_string(),
        1025,
        "not-an-email".to_string(),
        "password".to_string(),
        false,
    ))
    .unwrap();

    let error = client
        .send_html_mail("user@example.com", "Subject", "<p>body</p>".to_string())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Invalid sender email"));
}

#[tokio::test]
async fn test_send_html_mail_rejects_invalid_recipient_before_network() {
    let client = SmtpClient::new(SmtpConfig::localhost(1025)).unwrap();

    let error = client
        .send_html_mail("not-an-email", "Subject", "<p>body</p>".to_string())
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Invalid recipient email"));
}

#[tokio::test]
async fn test_send_multipart_mail_rejects_invalid_recipient_before_network() {
    let client = SmtpClient::new(SmtpConfig::localhost(1025)).unwrap();

    let error = client
        .send_multipart_mail(
            "not-an-email",
            "Subject",
            "plain text".to_string(),
            "<p>html</p>".to_string(),
        )
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Invalid recipient email"));
}

#[tokio::test]
async fn test_send_multipart_mail_rejects_invalid_sender_before_network() {
    let client = SmtpClient::new(SmtpConfig::new(
        "localhost".to_string(),
        1025,
        "not-an-email".to_string(),
        "password".to_string(),
        false,
    ))
    .unwrap();

    let error = client
        .send_multipart_mail(
            "user@example.com",
            "Subject",
            "plain text".to_string(),
            "<p>html</p>".to_string(),
        )
        .await
        .unwrap_err();

    assert!(error.to_string().contains("Invalid sender email"));
}

#[tokio::test]
async fn test_test_connection_surfaces_transport_errors() {
    let (client, listener) = local_relay().await;
    let error = expect_disconnect(listener, client.test_connection()).await;
    assert!(error.to_string().contains("SMTP connection test failed"));
}

#[tokio::test]
async fn sending_mail_surfaces_transport_errors() {
    let (client, listener) = local_relay().await;
    let send = client.send_text_mail("user@example.com", "Subject", "body".into());
    let error = expect_disconnect(listener, send).await;
    assert!(error.to_string().contains("Failed to send email"));

    let (client, listener) = local_relay().await;
    let send = client.send_multipart_mail(
        "user@example.com",
        "Subject",
        "body".into(),
        "<p>body</p>".into(),
    );
    let error = expect_disconnect(listener, send).await;
    assert!(error.to_string().contains("Failed to send multipart email"));
}

async fn local_relay() -> (SmtpClient, tokio::net::TcpListener) {
    // Close before the SMTP greeting so the test doesn't depend on OS connection retries.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let client = SmtpClient::new(SmtpConfig {
        host: addr.ip().to_string(),
        ..SmtpConfig::localhost(addr.port())
    })
    .unwrap();

    (client, listener)
}

async fn expect_disconnect(
    listener: tokio::net::TcpListener,
    operation: impl Future<Output = color_eyre::Result<()>>,
) -> color_eyre::Report {
    let disconnect = async {
        drop(listener.accept().await.unwrap());
    };
    let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(operation, disconnect)
    })
    .await
    .expect("SMTP connection test should fail quickly");
    result.unwrap_err()
}

#[tokio::test]
async fn tls_relay_starts_a_tls_handshake_before_smtp() {
    use tokio::{io::AsyncReadExt, net::TcpListener};

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = SmtpClient::new(SmtpConfig::new(
        "127.0.0.1".into(),
        listener.local_addr().unwrap().port(),
        "test@localhost".into(),
        "test".into(),
        true,
    ))
    .unwrap();

    let probe = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut header = [0; 6];
        stream.read_exact(&mut header).await.unwrap();
        assert_eq!(header[0], 0x16); // TLS handshake record
        assert_eq!(header[5], 0x01); // ClientHello
    };
    let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(client.test_connection(), probe)
    })
    .await
    .unwrap();
    assert!(result.is_err()); // The probe closes without a server certificate.
}

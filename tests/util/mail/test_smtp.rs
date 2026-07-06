use my_axum::util::mail::smtp::{SmtpClient, SmtpConfig};
use std::time::Duration;
use tokio::{io::AsyncReadExt, net::TcpListener};

async fn local_relay() -> (SmtpClient, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let client = SmtpClient::new(SmtpConfig {
        host: addr.ip().to_string(),
        ..SmtpConfig::localhost(addr.port())
    })
    .unwrap();
    (client, listener)
}

async fn expect_disconnect(
    listener: TcpListener,
    operation: impl Future<Output = color_eyre::Result<()>>,
) -> color_eyre::Report {
    let disconnect = async {
        drop(listener.accept().await.unwrap());
    };
    let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(operation, disconnect)
    })
    .await
    .expect("SMTP operation should fail quickly");
    result.unwrap_err()
}

#[tokio::test]
async fn test_smtp_config_and_address_validation() {
    let gmail = SmtpConfig::gmail("user@gmail.com".into(), "password".into());
    assert_eq!(
        (gmail.host.as_str(), gmail.port, gmail.use_tls),
        ("smtp.gmail.com", 587, true)
    );

    let localhost = SmtpConfig::localhost(1025);
    assert_eq!(
        (localhost.host.as_str(), localhost.port, localhost.use_tls),
        ("localhost", 1025, false)
    );

    assert!(
        SmtpClient::from_params(
            "localhost".into(),
            1025,
            "test@localhost".into(),
            "pw".into(),
            false
        )
        .is_ok()
    );

    let ok_sender = SmtpClient::new(SmtpConfig::localhost(1025)).unwrap();
    let bad_sender = SmtpClient::new(SmtpConfig::new(
        "localhost".into(),
        1025,
        "not-an-email".into(),
        "pw".into(),
        false,
    ))
    .unwrap();

    for err in [
        ok_sender
            .send_text_mail("not-an-email", "S", "b".into())
            .await
            .unwrap_err(),
        ok_sender
            .send_html_mail("not-an-email", "S", "<p>b</p>".into())
            .await
            .unwrap_err(),
        ok_sender
            .send_multipart_mail("not-an-email", "S", "b".into(), "<p>b</p>".into())
            .await
            .unwrap_err(),
    ] {
        assert!(err.to_string().contains("Invalid recipient email"));
    }

    for err in [
        bad_sender
            .send_text_mail("user@example.com", "S", "b".into())
            .await
            .unwrap_err(),
        bad_sender
            .send_html_mail("user@example.com", "S", "<p>b</p>".into())
            .await
            .unwrap_err(),
        bad_sender
            .send_multipart_mail("user@example.com", "S", "b".into(), "<p>b</p>".into())
            .await
            .unwrap_err(),
    ] {
        assert!(err.to_string().contains("Invalid sender email"));
    }
}

#[tokio::test]
async fn test_smtp_transport_errors_and_tls_handshake() {
    let (client, listener) = local_relay().await;
    assert!(
        expect_disconnect(listener, client.test_connection())
            .await
            .to_string()
            .contains("SMTP connection test failed")
    );

    let (client, listener) = local_relay().await;
    assert!(
        expect_disconnect(
            listener,
            client.send_text_mail("user@example.com", "S", "b".into())
        )
        .await
        .to_string()
        .contains("Failed to send email")
    );

    let (client, listener) = local_relay().await;
    assert!(
        expect_disconnect(
            listener,
            client.send_multipart_mail("user@example.com", "S", "b".into(), "<p>b</p>".into()),
        )
        .await
        .to_string()
        .contains("Failed to send multipart email")
    );

    // TLS relay starts a TLS ClientHello before SMTP banner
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
        assert_eq!((header[0], header[5]), (0x16, 0x01));
    };
    let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(client.test_connection(), probe)
    })
    .await
    .unwrap();
    assert!(result.is_err());
}

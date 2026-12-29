use my_axum::config::{
    app::{App, render_startup_banner},
    setting::Setting,
};
use my_axum::util::redact_url_credentials;

use crate::setup::app::TestApp;

#[tokio::test]
async fn test_app_new_with_invalid_database_url() {
    let mut setting = Setting::new();
    setting.database_url = "invalid://invalid".to_string();

    assert!(App::new(setting).await.is_err());
}

#[tokio::test]
async fn test_app_state_is_cloneable() {
    let test_app = TestApp::spawn_db_only().await;
    let app_state = test_app.create_app_state();
    let cloned = app_state.clone();

    let _db_1 = &app_state.db;
    let _db_2 = &cloned.db;
}

#[test]
fn redacts_database_url_password_before_logging() {
    let redacted = redact_url_credentials(
        "postgresql://postgres:password@localhost:5432/my_axum?sslmode=disable",
    );

    assert_eq!(
        redacted,
        "postgresql://postgres:***@localhost:5432/my_axum?sslmode=disable"
    );
    assert!(!redacted.contains("password"));
}

#[test]
fn leaves_urls_without_credentials_unchanged() {
    let url = "sqlite::memory:";

    assert_eq!(redact_url_credentials(url), url);
}

#[test]
fn renders_startup_banner_as_complete_block() {
    let banner = render_startup_banner("http://127.0.0.1:8000");

    assert!(banner.starts_with('\n'));
    assert!(banner.ends_with("\n\n"));
    assert!(banner.contains("Starter Server Started"));
    assert!(banner.contains("Server URL"));
    assert!(banner.contains("Swagger UI"));
    assert!(banner.contains("OpenAPI JSON"));
    assert!(banner.contains("http://127.0.0.1:8000/docs"));
    assert!(banner.contains("http://127.0.0.1:8000/docs/openapi.json"));
}

// Settings and telemetry providers are process globals. Isolate the startup
// environment so parallel tests never see this test's storage or exporters.
#[tokio::test]
async fn configured_storage_and_telemetry_start_and_shutdown() -> color_eyre::Result<()> {
    use my_axum::config::telemetry::{OtelProviders, get_subscriber};
    use my_axum::util::storage::Storage;
    use std::{env, process::Command};

    if env::var_os("AXUM_CONFIG_TEST_CHILD").is_none() {
        let mut child = Command::new(env::current_exe()?);
        for (key, _) in env::vars_os() {
            if key.to_string_lossy().starts_with("OTEL_") {
                child.env_remove(key);
            }
        }
        let status = child
            .arg("configured_storage_and_telemetry_start_and_shutdown")
            .env("AXUM_CONFIG_TEST_CHILD", "1")
            .env("RUST_LOG", "info")
            .env("S3_ENDPOINT", "http://127.0.0.1:9000")
            .env("S3_BUCKET", "uploads")
            .env("S3_REGION", "")
            .env("S3_PUBLIC_URL", "")
            .env("S3_ACCESS_KEY", "test")
            .env("S3_SECRET_KEY", "test")
            .env("BACKUP_S3_BUCKET", "backups")
            .env("OTEL_EXPORTER_OTLP_ENDPOINT", "http://127.0.0.1:0")
            .status()?;
        assert!(status.success());
        return Ok(());
    }

    let setting = Setting::new();
    let s3 = setting.s3.as_ref().unwrap();
    let backup = setting.backup_s3().unwrap();
    assert_eq!(backup.bucket, "backups");
    assert_eq!(backup.endpoint, s3.endpoint);
    assert_eq!(s3.bucket, "uploads");
    assert_eq!(s3.region, "auto");
    let storage = Storage::s3(s3)?;
    assert_eq!(
        storage.url_of("avatar.jpg"),
        "http://127.0.0.1:9000/uploads/avatar.jpg"
    );

    let ttl = std::time::Duration::from_secs(60);
    let download = storage
        .presign_download("avatar.jpg", "avatar.jpg", ttl)
        .await?;
    let preview = storage
        .presign_preview("avatar.jpg", Some("avatar.jpg"), ttl)
        .await?;
    for (url, disposition) in [(download, "attachment"), (preview, "inline")] {
        let url = reqwest::Url::parse(&url)?;
        assert_eq!(url.path(), "/uploads/avatar.jpg");
        assert!(url.query_pairs().any(|(key, value)| {
            key == "response-content-disposition" && value.starts_with(disposition)
        }));
    }

    let providers = OtelProviders::from_env()?.unwrap();
    let subscriber = get_subscriber("logs/test", false, Some(&providers));
    tracing::subscriber::with_default(subscriber, || {
        assert!(tracing::enabled!(tracing::Level::ERROR));
    });
    providers.shutdown();
    Ok(())
}

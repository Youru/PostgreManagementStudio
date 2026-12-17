//! Connectivity tests against a real PostgreSQL. They need Docker.
#![allow(clippy::unwrap_used)]

use pgv_core::connection::{ConnectionSettings, Password, SslMode, test_connection};
use pretty_assertions::assert_eq;
use testcontainers_modules::{
    postgres::Postgres,
    testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner},
};

async fn start() -> (ContainerAsync<Postgres>, ConnectionSettings) {
    let container = Postgres::default()
        .with_tag("17-alpine")
        .start()
        .await
        .unwrap();
    let settings = ConnectionSettings {
        name: "test".into(),
        host: container.get_host().await.unwrap().to_string(),
        port: container.get_host_port_ipv4(5432).await.unwrap(),
        database: "postgres".into(),
        user: "postgres".into(),
        ssl_mode: SslMode::Prefer,
    };
    (container, settings)
}

#[tokio::test]
async fn test_connection_with_valid_settings_returns_version() {
    let (_container, settings) = start().await;

    let info = test_connection(settings, Some(&Password::new("postgres")))
        .await
        .unwrap();

    assert!(info.version.starts_with("17."), "{}", info.version);
}

#[tokio::test]
async fn test_connection_with_bad_settings_returns_specific_codes() {
    const AUTH: &str = "connection.authentication_failed";
    let (_container, valid) = start().await;
    let unknown_database = ConnectionSettings {
        database: "nope".into(),
        ..valid.clone()
    };
    let tls_required = ConnectionSettings {
        ssl_mode: SslMode::Require,
        ..valid.clone()
    };
    let cases = [
        (valid.clone(), Some("wrong"), AUTH),
        (valid, None, AUTH),
        (
            unknown_database,
            Some("postgres"),
            "connection.unknown_database",
        ),
        (tls_required, Some("postgres"), "connection.tls"),
    ];

    for (settings, password, expected) in cases {
        let password = password.map(Password::new);
        let error = test_connection(settings, password.as_ref())
            .await
            .unwrap_err();

        assert_eq!(error.code(), expected, "{error}");
    }
}

#[tokio::test]
async fn test_connection_with_closed_port_is_unreachable() {
    // Bind then release a port so that nothing listens on it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let settings = ConnectionSettings {
        name: "test".into(),
        host: "127.0.0.1".into(),
        port,
        database: "postgres".into(),
        user: "postgres".into(),
        ssl_mode: SslMode::Disable,
    };

    let error = test_connection(settings, None).await.unwrap_err();

    assert_eq!(error.code(), "connection.unreachable", "{error}");
}

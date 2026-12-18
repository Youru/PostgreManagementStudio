//! Connectivity tests against a real PostgreSQL. They need Docker.
#![allow(clippy::unwrap_used)]

mod common;

use pgv_core::connection::{ConnectionSettings, Password, SslMode, test_connection};
use pretty_assertions::assert_eq;

#[tokio::test]
async fn test_connection_with_valid_settings_returns_version() {
    let (_container, settings) = common::start().await;

    let info = test_connection(settings, Some(&Password::new(common::PASSWORD)))
        .await
        .unwrap();

    assert!(info.version.starts_with("17."), "{}", info.version);
}

#[tokio::test]
async fn test_connection_with_bad_settings_returns_specific_codes() {
    const AUTH: &str = "connection.authentication_failed";
    let (_container, valid) = common::start().await;
    let unknown_database = ConnectionSettings {
        database: "nope".into(),
        ..valid.clone()
    };
    let tls_required = ConnectionSettings {
        ssl_mode: SslMode::Require,
        all_databases: false,
        ..valid.clone()
    };
    let cases = [
        (valid.clone(), Some("wrong"), AUTH),
        (valid, None, AUTH),
        (
            unknown_database,
            Some(common::PASSWORD),
            "connection.unknown_database",
        ),
        (tls_required, Some(common::PASSWORD), "connection.tls"),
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
        all_databases: false,
    };

    let error = test_connection(settings, None).await.unwrap_err();

    assert_eq!(error.code(), "connection.unreachable", "{error}");
}

//! Starts a disposable PostgreSQL. Needs Docker.

use pgv_core::connection::{ConnectionSettings, SslMode};
use testcontainers_modules::{
    postgres::Postgres,
    testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner},
};

/// Password of the `postgres` user.
pub const PASSWORD: &str = "postgres";

/// The server stops when the returned container is dropped.
pub async fn start() -> (ContainerAsync<Postgres>, ConnectionSettings) {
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
        all_databases: false,
    };
    (container, settings)
}

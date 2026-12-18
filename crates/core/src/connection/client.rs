use std::time::{Duration, Instant};

use native_tls::TlsConnector;
use postgres_native_tls::MakeTlsConnector;
use serde::Serialize;
use specta::Type;
use tokio_postgres::{Client, Config, config};

use super::{ConnectionSettings, Password, SslMode};
use crate::CoreError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// What a successful connection test reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub version: String,
    /// Time needed to connect and run one query.
    pub elapsed_ms: u32,
}

/// Connects to the server, reads its version and disconnects.
///
/// # Errors
/// Fails when the settings are invalid, or the server cannot be reached, refuses the
/// credentials or does not answer within ten seconds.
pub async fn test_connection(
    settings: ConnectionSettings,
    password: Option<&Password>,
) -> Result<ServerInfo, CoreError> {
    let settings = settings.normalized()?;
    let start = Instant::now();
    let version = tokio::time::timeout(CONNECT_TIMEOUT, read_version(&settings, password))
        .await
        .map_err(|_| CoreError::Timeout)??;
    Ok(ServerInfo {
        version,
        elapsed_ms: u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX),
    })
}

/// Opens a connection that stays usable until the returned client is dropped. The connector
/// is needed to cancel queries, which takes a connection of its own.
pub(super) async fn open(
    settings: ConnectionSettings,
    password: Option<&Password>,
) -> Result<(Client, MakeTlsConnector), CoreError> {
    let settings = settings.normalized()?;
    tokio::time::timeout(CONNECT_TIMEOUT, connect(&settings, password))
        .await
        .map_err(|_| CoreError::Timeout)?
}

async fn read_version(
    settings: &ConnectionSettings,
    password: Option<&Password>,
) -> Result<String, CoreError> {
    let (client, _) = connect(settings, password).await?;
    let row = client
        .query_one("SELECT current_setting('server_version')", &[])
        .await?;
    Ok(row.try_get(0)?)
}

async fn connect(
    settings: &ConnectionSettings,
    password: Option<&Password>,
) -> Result<(Client, MakeTlsConnector), CoreError> {
    let mut config = Config::new();
    config
        .host(&settings.host)
        .port(settings.port)
        .dbname(&settings.database)
        .user(&settings.user)
        .application_name("PostgreManagementStudio")
        .ssl_mode(match settings.ssl_mode {
            SslMode::Disable => config::SslMode::Disable,
            SslMode::Prefer => config::SslMode::Prefer,
            SslMode::Require | SslMode::VerifyFull => config::SslMode::Require,
        });
    if let Some(password) = password {
        config.password(password.expose());
    }

    // Like libpq, only verify-full checks who is at the other end.
    let verify = settings.ssl_mode == SslMode::VerifyFull;
    let tls = TlsConnector::builder()
        .danger_accept_invalid_certs(!verify)
        .danger_accept_invalid_hostnames(!verify)
        .build()
        .map_err(|e| CoreError::Tls(e.to_string()))?;

    let tls = MakeTlsConnector::new(tls);

    let (client, connection) = config.connect(tls.clone()).await?;
    // The task ends by itself once the client is dropped.
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            tracing::warn!("connection closed with an error: {e}");
        }
    });
    Ok((client, tls))
}

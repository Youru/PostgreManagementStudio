use std::{
    error::Error as _,
    io,
    time::{Duration, Instant},
};

use native_tls::TlsConnector;
use postgres_native_tls::MakeTlsConnector;
use serde::Serialize;
use specta::Type;
use tokio_postgres::{Client, Config, config, error::SqlState};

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

async fn read_version(
    settings: &ConnectionSettings,
    password: Option<&Password>,
) -> Result<String, CoreError> {
    let client = connect(settings, password).await?;
    client
        .query_one("SELECT current_setting('server_version')", &[])
        .await
        .and_then(|row| row.try_get(0))
        .map_err(|e| connect_error(&e))
}

async fn connect(
    settings: &ConnectionSettings,
    password: Option<&Password>,
) -> Result<Client, CoreError> {
    let mut config = Config::new();
    config
        .host(&settings.host)
        .port(settings.port)
        .dbname(&settings.database)
        .user(&settings.user)
        .application_name("PostgreViewer")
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

    let (client, connection) = config
        .connect(MakeTlsConnector::new(tls))
        .await
        .map_err(|e| connect_error(&e))?;
    // The task ends by itself once the client is dropped.
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            tracing::warn!("connection closed with an error: {e}");
        }
    });
    Ok(client)
}

fn connect_error(error: &tokio_postgres::Error) -> CoreError {
    if let Some(db) = error.as_db_error() {
        let message = db.message().to_owned();
        let code = db.code();
        return if *code == SqlState::INVALID_PASSWORD
            || *code == SqlState::INVALID_AUTHORIZATION_SPECIFICATION
        {
            CoreError::AuthenticationFailed(message)
        } else if *code == SqlState::INVALID_CATALOG_NAME {
            CoreError::UnknownDatabase(message)
        } else {
            CoreError::Database(message)
        };
    }
    let Some(cause) = error.source() else {
        return CoreError::Database(error.to_string());
    };
    let message = cause.to_string();
    // tokio-postgres does not expose its error kinds, hence the two message checks.
    if cause.is::<io::Error>() {
        CoreError::Unreachable(message)
    } else if message == "password missing" {
        CoreError::AuthenticationFailed(message)
    } else if cause.is::<native_tls::Error>() || message == "server does not support TLS" {
        CoreError::Tls(message)
    } else {
        CoreError::Database(format!("{error}: {message}"))
    }
}

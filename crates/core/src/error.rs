use crate::connection::ConnectionId;

/// Errors produced by the core crate.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("connection {0} not found")]
    ConnectionNotFound(ConnectionId),
    #[error("invalid connection: {0}")]
    InvalidConnection(&'static str),
    #[error("server unreachable: {0}")]
    Unreachable(String),
    #[error("the server did not answer in time")]
    Timeout,
    #[error("authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("unknown database: {0}")]
    UnknownDatabase(String),
    #[error("TLS error: {0}")]
    Tls(String),
    #[error("database error: {0}")]
    Database(String),
    #[error("password storage error: {0}")]
    SecretStore(#[from] keyring::Error),
    #[error("could not access the connections file: {0}")]
    Storage(#[from] std::io::Error),
    #[error("the connections file is not valid: {0}")]
    CorruptStorage(#[from] serde_json::Error),
}

impl CoreError {
    /// Stable machine-readable code sent to the front-end.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::ConnectionNotFound(_) => "connection.not_found",
            Self::InvalidConnection(_) => "connection.invalid",
            Self::Unreachable(_) => "connection.unreachable",
            Self::Timeout => "connection.timeout",
            Self::AuthenticationFailed(_) => "connection.authentication_failed",
            Self::UnknownDatabase(_) => "connection.unknown_database",
            Self::Tls(_) => "connection.tls",
            Self::Database(_) => "database.error",
            Self::SecretStore(_) => "secrets.error",
            Self::Storage(_) => "storage.error",
            Self::CorruptStorage(_) => "storage.corrupt",
        }
    }
}

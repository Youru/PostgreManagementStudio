use std::{error::Error as _, io};

use tokio_postgres::error::SqlState;

use crate::{connection::ConnectionId, query::SqlError};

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
    #[error("the connection is closed")]
    ConnectionClosed,
    #[error("{}", .0.message)]
    Query(Box<SqlError>),
    #[error("{0}")]
    QueryCancelled(String),
    #[error("the connection was lost while the query was running")]
    QueryInterrupted,
    #[error("COPY FROM STDIN and COPY TO STDOUT are not supported")]
    UnsupportedCopy,
    #[error("the statement returns no rows")]
    ExportWithoutRows,
    #[error("could not write the file: {0}")]
    ExportFile(std::io::Error),
    #[error("could not import the file: {0}")]
    ImportFile(String),
    #[error("the script needs psql")]
    PsqlScript,
    #[error("table not found: {0}")]
    TableNotFound(String),
    #[error("unknown or read-only column: {0}")]
    UnknownColumn(String),
    #[error("the rows of this relation cannot be changed")]
    ReadOnlyTable,
    #[error("a row was changed or deleted meanwhile")]
    RowChanged,
    #[error("database error: {0}")]
    Database(String),
    #[error("password storage error: {0}")]
    SecretStore(#[from] keyring::Error),
    #[error("could not access the application files: {0}")]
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
            Self::ConnectionClosed => "connection.closed",
            Self::Query(_) => "query.failed",
            Self::QueryCancelled(_) => "query.cancelled",
            Self::QueryInterrupted => "query.interrupted",
            Self::UnsupportedCopy => "query.unsupported_copy",
            Self::ExportWithoutRows => "export.without_rows",
            Self::ExportFile(_) => "export.file",
            Self::ImportFile(_) => "import.file",
            Self::PsqlScript => "import.psql_script",
            Self::TableNotFound(_) => "table.not_found",
            Self::UnknownColumn(_) => "table.unknown_column",
            Self::ReadOnlyTable => "table.read_only",
            Self::RowChanged => "table.row_changed",
            Self::Database(_) => "database.error",
            Self::SecretStore(_) => "secrets.error",
            Self::Storage(_) => "storage.error",
            Self::CorruptStorage(_) => "storage.corrupt",
        }
    }
}

impl From<tokio_postgres::Error> for CoreError {
    fn from(error: tokio_postgres::Error) -> Self {
        if let Some(db) = error.as_db_error() {
            return from_db_error(db);
        }
        if error.is_closed() {
            return Self::ConnectionClosed;
        }
        let Some(cause) = error.source() else {
            return Self::Database(error.to_string());
        };
        let message = cause.to_string();
        // tokio-postgres does not expose its error kinds, hence the two message checks.
        if cause.is::<io::Error>() {
            Self::Unreachable(message)
        } else if message == "password missing" {
            Self::AuthenticationFailed(message)
        } else if cause.is::<native_tls::Error>() || message == "server does not support TLS" {
            Self::Tls(message)
        } else {
            Self::Database(format!("{error}: {message}"))
        }
    }
}

fn from_db_error(error: &tokio_postgres::error::DbError) -> CoreError {
    let message = error.message().to_owned();
    let is = |code: &SqlState| error.code() == code;
    if is(&SqlState::INVALID_PASSWORD) || is(&SqlState::INVALID_AUTHORIZATION_SPECIFICATION) {
        CoreError::AuthenticationFailed(message)
    } else if is(&SqlState::INVALID_CATALOG_NAME) {
        CoreError::UnknownDatabase(message)
    } else if is(&SqlState::ADMIN_SHUTDOWN) || is(&SqlState::CRASH_SHUTDOWN) {
        CoreError::ConnectionClosed
    } else {
        CoreError::Database(message)
    }
}

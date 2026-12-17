use pgv_core::{CoreError, query::SqlError};
use serde::Serialize;
use specta::Type;

/// Error shape returned to the front-end: `{ code, message, sql }`.
#[derive(Debug, Serialize, Type)]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
    /// Set when the server refused a statement of the user.
    pub sql: Option<Box<SqlError>>,
}

impl CommandError {
    /// Hides the details of an unexpected failure, which only go to the log.
    pub fn internal(error: impl std::fmt::Display) -> Self {
        tracing::error!("internal error: {error}");
        Self {
            code: "internal",
            message: "internal error".to_owned(),
            sql: None,
        }
    }
}

impl From<CoreError> for CommandError {
    fn from(e: CoreError) -> Self {
        Self {
            code: e.code(),
            message: e.to_string(),
            sql: match e {
                CoreError::Query(error) => Some(error),
                _ => None,
            },
        }
    }
}

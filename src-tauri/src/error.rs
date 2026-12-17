use serde::Serialize;
use specta::Type;

/// Error shape returned to the front-end: `{ code, message }`.
#[derive(Debug, Serialize, Type)]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
}

impl CommandError {
    /// Hides the details of an unexpected failure, which only go to the log.
    pub fn internal(error: impl std::fmt::Display) -> Self {
        tracing::error!("internal error: {error}");
        Self {
            code: "internal",
            message: "internal error".to_owned(),
        }
    }
}

impl From<pgv_core::CoreError> for CommandError {
    fn from(e: pgv_core::CoreError) -> Self {
        Self {
            code: e.code(),
            message: e.to_string(),
        }
    }
}

use pgv_core::{
    CoreError,
    connection::ConnectionId,
    history::{HistoryEntry, HistoryStore},
};
use tauri::{AppHandle, Manager};

use crate::error::CommandError;

/// Returns the statements run on a connection, the latest first.
#[tauri::command]
pub async fn list_history(
    app: AppHandle,
    connection: ConnectionId,
) -> Result<Vec<HistoryEntry>, CommandError> {
    with_history(app, move |history| history.list(connection)).await
}

/// Adds a statement to the history of a connection.
#[tauri::command]
pub async fn record_history(
    app: AppHandle,
    connection: ConnectionId,
    entry: HistoryEntry,
) -> Result<(), CommandError> {
    with_history(app, move |history| history.record(connection, &entry)).await
}

/// Erases the history of a connection.
#[tauri::command]
pub async fn clear_history(app: AppHandle, connection: ConnectionId) -> Result<(), CommandError> {
    with_history(app, move |history| history.clear(connection)).await
}

// The store does file I/O, which must not block the async runtime.
pub(super) async fn with_history<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&HistoryStore) -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CommandError> {
    tauri::async_runtime::spawn_blocking(move || action(&app.state::<HistoryStore>()))
        .await
        .map_err(CommandError::internal)?
        .map_err(Into::into)
}

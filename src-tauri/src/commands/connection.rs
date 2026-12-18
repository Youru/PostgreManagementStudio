use pgv_core::{
    CoreError,
    connection::{
        self, ConnectionDraft, ConnectionId, ConnectionProfile, ConnectionStore, ServerInfo,
        SessionId, Sessions,
    },
};
use tauri::{AppHandle, Manager, State};

use super::history::with_history;
use crate::error::CommandError;

/// Returns the saved connections.
#[tauri::command]
pub async fn list_connections(app: AppHandle) -> Result<Vec<ConnectionProfile>, CommandError> {
    with_store(app, ConnectionStore::list).await
}

/// Creates or updates a connection.
#[tauri::command]
pub async fn save_connection(
    app: AppHandle,
    draft: ConnectionDraft,
) -> Result<ConnectionProfile, CommandError> {
    with_store(app, move |store| store.save(draft)).await
}

/// Deletes a connection, its stored password and its history.
#[tauri::command]
pub async fn delete_connection(app: AppHandle, id: ConnectionId) -> Result<(), CommandError> {
    // First, so that a failure leaves a connection from which to try again.
    with_history(app.clone(), move |history| history.clear(id)).await?;
    with_store(app, move |store| store.delete(id)).await
}

/// Tries to connect with the draft, without saving it.
#[tauri::command]
pub async fn test_connection(
    app: AppHandle,
    draft: ConnectionDraft,
) -> Result<ServerInfo, CommandError> {
    let settings = draft.settings.clone();
    let password = with_store(app, move |store| store.resolve_password(&draft)).await?;
    Ok(connection::test_connection(settings, password.as_ref()).await?)
}

/// Opens a session on a saved connection, replacing the one with the same identifier. It
/// goes to `database` when given, rather than to the one of the connection.
#[tauri::command]
pub async fn open_session(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    id: SessionId,
    connection: ConnectionId,
    database: Option<String>,
) -> Result<(), CommandError> {
    let (mut settings, password) =
        with_store(app, move |store| store.credentials(connection)).await?;
    if let Some(database) = database {
        settings.database = database;
    }
    Ok(sessions.open(id, settings, password.as_ref()).await?)
}

/// Closes a session; does nothing when it is not open.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes the state by value
pub fn close_session(sessions: State<'_, Sessions>, id: SessionId) {
    sessions.close(id);
}

// The store does file and keyring I/O, which must not block the async runtime.
async fn with_store<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&ConnectionStore) -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CommandError> {
    tauri::async_runtime::spawn_blocking(move || action(&app.state::<ConnectionStore>()))
        .await
        .map_err(CommandError::internal)?
        .map_err(Into::into)
}

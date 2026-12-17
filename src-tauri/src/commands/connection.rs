use pgv_core::{
    CoreError,
    connection::{
        self, ConnectionDraft, ConnectionId, ConnectionProfile, ConnectionStore, ServerInfo,
    },
};
use tauri::{AppHandle, Manager};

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

/// Deletes a connection and its stored password.
#[tauri::command]
pub async fn delete_connection(app: AppHandle, id: ConnectionId) -> Result<(), CommandError> {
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

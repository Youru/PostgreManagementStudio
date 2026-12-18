use pgv_core::{
    connection::{SessionId, Sessions},
    schema::{self, Schema},
};
use tauri::State;

use crate::error::CommandError;

/// Lists the databases of the server the session's user may connect to.
#[tauri::command]
pub async fn list_databases(
    sessions: State<'_, Sessions>,
    id: SessionId,
) -> Result<Vec<String>, CommandError> {
    let client = sessions.client(id)?;
    Ok(schema::list_databases(&client).await?)
}

/// Reads the schemas, relations and columns of an open connection.
#[tauri::command]
pub async fn load_schema(
    sessions: State<'_, Sessions>,
    id: SessionId,
) -> Result<Vec<Schema>, CommandError> {
    let client = sessions.client(id)?;
    Ok(schema::load(&client).await?)
}

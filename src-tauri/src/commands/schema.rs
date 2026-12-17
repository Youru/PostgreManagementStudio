use pgv_core::{
    connection::{SessionId, Sessions},
    schema::{self, Schema},
};
use tauri::State;

use crate::error::CommandError;

/// Reads the schemas, relations and columns of an open connection.
#[tauri::command]
pub async fn load_schema(
    sessions: State<'_, Sessions>,
    id: SessionId,
) -> Result<Vec<Schema>, CommandError> {
    let client = sessions.client(id)?;
    Ok(schema::load(&client).await?)
}

use pgv_core::{
    connection::{ConnectionId, Sessions},
    query::{self, QueryResult},
};
use tauri::State;

use crate::error::CommandError;

const MAX_ROWS: u32 = 10_000;

/// Runs one SQL statement on an open connection and returns its first rows.
#[tauri::command]
pub async fn run_query(
    sessions: State<'_, Sessions>,
    id: ConnectionId,
    sql: String,
) -> Result<QueryResult, CommandError> {
    let client = sessions.client(id)?;
    Ok(query::run(&client, &sql, MAX_ROWS).await?)
}

/// Asks the server to stop the statement being run on a connection.
#[tauri::command]
pub async fn cancel_query(
    sessions: State<'_, Sessions>,
    id: ConnectionId,
) -> Result<(), CommandError> {
    Ok(sessions.cancel(id).await?)
}

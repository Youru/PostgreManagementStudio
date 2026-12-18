use pgv_core::{
    connection::{SessionId, Sessions},
    table::{self, TableChanges, TablePage, TableQuery, TableRef},
};
use tauri::State;

use crate::error::CommandError;

/// Reads a page of rows of a table, filtered and sorted.
#[tauri::command]
pub async fn read_table(
    sessions: State<'_, Sessions>,
    id: SessionId,
    query: TableQuery,
) -> Result<TablePage, CommandError> {
    let client = sessions.client(id)?;
    Ok(table::read_page(&client, &query).await?)
}

/// Saves changes to the rows of a table in one transaction; returns the rows changed.
#[tauri::command]
pub async fn save_table(
    sessions: State<'_, Sessions>,
    id: SessionId,
    table: TableRef,
    changes: TableChanges,
) -> Result<u32, CommandError> {
    let client = sessions.client(id)?;
    let count = table::save(&client, &table, &changes).await?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

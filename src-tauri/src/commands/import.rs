use std::path::PathBuf;

use pgv_core::{
    connection::{SessionId, Sessions},
    import::{self, ColumnMapping, ImportPreview, ImportSummary, RowFormat},
};
use tauri::State;

use super::export::Transfers;
use crate::error::CommandError;

/// Reads the columns and the first rows of a file to import.
#[tauri::command]
pub async fn preview_import(
    path: PathBuf,
    format: RowFormat,
) -> Result<ImportPreview, CommandError> {
    // Reading the file blocks.
    tauri::async_runtime::spawn_blocking(move || import::preview(&path, &format))
        .await
        .map_err(CommandError::internal)?
        .map_err(Into::into)
}

/// Inserts the rows of a file into a table, all or none, using a session of its own.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // each one is a field of the request
pub async fn import_rows(
    sessions: State<'_, Sessions>,
    transfers: State<'_, Transfers>,
    id: SessionId,
    path: PathBuf,
    format: RowFormat,
    schema: String,
    table: String,
    columns: Vec<ColumnMapping>,
) -> Result<ImportSummary, CommandError> {
    let client = sessions.client(id)?;
    let transfer = transfers.start(id);
    let target = (schema.as_str(), table.as_str());
    Ok(import::import_rows(
        &client,
        &path,
        &format,
        target,
        &columns,
        &transfer.progress,
    )
    .await?)
}

/// Runs a SQL script, all or nothing, using a session of its own.
#[tauri::command]
pub async fn run_script(
    sessions: State<'_, Sessions>,
    transfers: State<'_, Transfers>,
    id: SessionId,
    path: PathBuf,
) -> Result<ImportSummary, CommandError> {
    let client = sessions.client(id)?;
    // Only so that it can be cancelled like the others.
    let _transfer = transfers.start(id);
    Ok(import::run_script(&client, &path).await?)
}

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use pgv_core::{
    connection::{SessionId, Sessions},
    export::{self, ExportFormat, ExportSummary, Progress},
};
use tauri::State;

use crate::error::CommandError;

/// Exports running, by the session they use.
#[derive(Default)]
pub struct Exports(Mutex<HashMap<SessionId, Arc<Progress>>>);

impl Exports {
    // The map stays consistent whatever happens to a holder of the lock.
    fn lock(&self) -> MutexGuard<'_, HashMap<SessionId, Arc<Progress>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Writes every row of a query to a file, using a session of its own.
#[tauri::command]
pub async fn export_query(
    sessions: State<'_, Sessions>,
    exports: State<'_, Exports>,
    id: SessionId,
    sql: String,
    format: ExportFormat,
    path: PathBuf,
) -> Result<ExportSummary, CommandError> {
    let client = sessions.client(id)?;
    let progress = Arc::new(Progress::default());
    exports.lock().insert(id, Arc::clone(&progress));
    let result = export::export(&client, &sql, &format, &path, &progress).await;
    exports.lock().remove(&id);
    Ok(result?)
}

/// Rows written so far by an export; none when it is not running.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes the state by value
pub fn export_progress(exports: State<'_, Exports>, id: SessionId) -> Option<u32> {
    exports.lock().get(&id).map(|progress| progress.rows())
}

/// Stops an export; it then fails by itself.
#[tauri::command]
pub async fn cancel_export(
    sessions: State<'_, Sessions>,
    exports: State<'_, Exports>,
    id: SessionId,
) -> Result<(), CommandError> {
    let progress = exports.lock().get(&id).cloned();
    let Some(progress) = progress else {
        return Ok(());
    };
    progress.cancel();
    Ok(sessions.cancel(id).await?)
}

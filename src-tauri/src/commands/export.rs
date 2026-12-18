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

/// Exports and imports running, by the session they use.
#[derive(Default)]
pub struct Transfers(Mutex<HashMap<SessionId, Arc<Progress>>>);

impl Transfers {
    /// Follows a transfer until the returned guard is dropped.
    pub fn start(&self, id: SessionId) -> TransferGuard<'_> {
        let progress = Arc::new(Progress::default());
        self.lock().insert(id, Arc::clone(&progress));
        TransferGuard {
            transfers: self,
            id,
            progress,
        }
    }

    // The map stays consistent whatever happens to a holder of the lock.
    fn lock(&self) -> MutexGuard<'_, HashMap<SessionId, Arc<Progress>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct TransferGuard<'a> {
    transfers: &'a Transfers,
    id: SessionId,
    pub progress: Arc<Progress>,
}

impl Drop for TransferGuard<'_> {
    fn drop(&mut self) {
        self.transfers.lock().remove(&self.id);
    }
}

/// Writes every row of a query to a file, using a session of its own.
#[tauri::command]
pub async fn export_query(
    sessions: State<'_, Sessions>,
    transfers: State<'_, Transfers>,
    id: SessionId,
    sql: String,
    format: ExportFormat,
    path: PathBuf,
) -> Result<ExportSummary, CommandError> {
    let client = sessions.client(id)?;
    let transfer = transfers.start(id);
    Ok(export::export(&client, &sql, &format, &path, &transfer.progress).await?)
}

/// Rows written or read so far by an export or an import; none when it is not running.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri passes the state by value
pub fn transfer_progress(transfers: State<'_, Transfers>, id: SessionId) -> Option<u32> {
    transfers.lock().get(&id).map(|progress| progress.rows())
}

/// Stops an export or an import; it then fails by itself.
#[tauri::command]
pub async fn cancel_transfer(
    sessions: State<'_, Sessions>,
    transfers: State<'_, Transfers>,
    id: SessionId,
) -> Result<(), CommandError> {
    let progress = transfers.lock().get(&id).cloned();
    let Some(progress) = progress else {
        return Ok(());
    };
    progress.cancel();
    Ok(sessions.cancel(id).await?)
}

//! Statements run on each connection.

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write as _},
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{CoreError, connection::ConnectionId};

const MAX_ENTRIES: usize = 1_000;
const MAX_BYTES: usize = 10 * 1024 * 1024;

/// A statement that was sent to the server, and how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub sql: String,
    /// ISO 8601 date in UTC.
    pub executed_at: String,
    pub status: HistoryStatus,
    pub elapsed_ms: u32,
    /// Rows returned or changed, when it is known and makes sense.
    pub row_count: Option<u32>,
    /// What the server answered to a statement it refused.
    pub error: Option<String>,
    /// Where it ran; missing from entries recorded before databases could be chosen.
    #[serde(default)]
    pub database: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum HistoryStatus {
    Succeeded,
    Failed,
    Cancelled,
}

/// One file per connection, with one JSON entry per line, the latest at the end.
///
/// All methods block, so run them outside the async executor.
pub struct HistoryStore {
    directory: PathBuf,
    lock: Mutex<()>,
}

impl HistoryStore {
    /// Creates a store writing in `directory`, which may not exist yet.
    #[must_use]
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            lock: Mutex::new(()),
        }
    }

    /// Adds an entry at the end of the history of a connection.
    ///
    /// # Errors
    /// Fails when the file cannot be written.
    pub fn record(&self, id: ConnectionId, entry: &HistoryEntry) -> Result<(), CoreError> {
        // The line break comes first, so a line cut by a crash does not spoil the next one.
        let line = format!("\n{}", serde_json::to_string(entry)?);
        let _guard = self.lock();
        fs::create_dir_all(&self.directory)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path(id))?;
        Ok(file.write_all(line.as_bytes())?)
    }

    /// Returns the history of a connection, the latest entry first, and drops the oldest
    /// entries from the file when there are too many. Unreadable lines are ignored.
    ///
    /// # Errors
    /// Fails when the file cannot be read, or rewritten when it is too large.
    pub fn list(&self, id: ConnectionId) -> Result<Vec<HistoryEntry>, CoreError> {
        let _guard = self.lock();
        let content = match fs::read(self.path(id)) {
            Ok(content) => content,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let content = String::from_utf8_lossy(&content);
        let lines: Vec<_> = content.lines().filter(|line| !line.is_empty()).collect();
        let kept = latest(&lines);
        if kept.len() < lines.len() {
            let temporary = self.path(id).with_extension("jsonl.tmp");
            fs::write(&temporary, format!("\n{}", kept.join("\n")))?;
            fs::rename(&temporary, self.path(id))?;
        }
        Ok(kept
            .iter()
            .rev()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect())
    }

    /// Erases the history of a connection; does nothing when there is none.
    ///
    /// # Errors
    /// Fails when the file cannot be deleted.
    pub fn clear(&self, id: ConnectionId) -> Result<(), CoreError> {
        let _guard = self.lock();
        match fs::remove_file(self.path(id)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn path(&self, id: ConnectionId) -> PathBuf {
        self.directory.join(format!("{id}.jsonl"))
    }

    // The guarded data is the files themselves, so a poisoned lock is still usable.
    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The last lines that fit within the limits.
fn latest<'a, 'b>(lines: &'a [&'b str]) -> &'a [&'b str] {
    let mut bytes = 0;
    let count = lines
        .iter()
        .rev()
        .take(MAX_ENTRIES)
        .take_while(|line| {
            bytes += line.len();
            bytes <= MAX_BYTES
        })
        .count();
    &lines[lines.len() - count..]
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;

    fn fixture() -> (TempDir, HistoryStore, ConnectionId) {
        let dir = TempDir::new().unwrap();
        let store = HistoryStore::new(dir.path().join("history"));
        (dir, store, ConnectionId::random())
    }

    fn entry(sql: &str) -> HistoryEntry {
        HistoryEntry {
            sql: sql.into(),
            executed_at: "2026-01-02T03:04:05.678Z".into(),
            status: HistoryStatus::Succeeded,
            elapsed_ms: 12,
            row_count: Some(3),
            error: None,
            database: Some("app".into()),
        }
    }

    #[test]
    fn list_returns_latest_first_for_each_connection() {
        let (_dir, store, id) = fixture();
        store.record(id, &entry("select\n 'é'")).unwrap();
        store.record(id, &entry("select 2")).unwrap();

        let entries = store.list(id).unwrap();

        assert_eq!(entries, [entry("select 2"), entry("select\n 'é'")]);
        assert_eq!(store.list(ConnectionId::random()).unwrap(), []);
    }

    #[test]
    fn list_ignores_a_line_cut_by_a_crash() {
        let (_dir, store, id) = fixture();
        store.record(id, &entry("a")).unwrap();
        let content = fs::read(store.path(id)).unwrap();
        fs::write(
            store.path(id),
            [&content[..], b"\n{\"sql\":\"\xc3"].concat(),
        )
        .unwrap();
        store.record(id, &entry("b")).unwrap();

        let entries = store.list(id).unwrap();

        assert_eq!(entries, [entry("b"), entry("a")]);
    }

    #[test]
    fn list_drops_the_oldest_entries_from_the_file() {
        let (_dir, store, id) = fixture();
        for i in 0..MAX_ENTRIES + 5 {
            store.record(id, &entry(&i.to_string())).unwrap();
        }

        let entries = store.list(id).unwrap();
        store.record(id, &entry("new")).unwrap();

        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries.last().unwrap().sql, "5");
        let content = fs::read_to_string(store.path(id)).unwrap();
        assert_eq!(content.trim().lines().count(), MAX_ENTRIES + 1);
    }

    #[test]
    fn latest_stops_at_the_size_limit() {
        let large = "x".repeat(MAX_BYTES / 2);

        assert_eq!(latest(&["a", &large, &large]).len(), 2);
        assert_eq!(latest(&[&large, &large, "a"]).len(), 2);
    }

    #[test]
    fn clear_erases_the_file_and_accepts_none() {
        let (_dir, store, id) = fixture();
        store.record(id, &entry("a")).unwrap();

        store.clear(id).unwrap();
        store.clear(id).unwrap();

        assert!(!store.path(id).exists());
    }
}

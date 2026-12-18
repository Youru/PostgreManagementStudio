use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};

use super::{
    ConnectionDraft, ConnectionId, ConnectionProfile, ConnectionSettings, Password, PasswordChange,
    SecretStore,
};
use crate::CoreError;

/// Saved connections: settings in a JSON file, passwords in a [`SecretStore`].
///
/// All methods block, so run them outside the async executor.
pub struct ConnectionStore {
    path: PathBuf,
    secrets: Box<dyn SecretStore>,
    lock: Mutex<()>,
}

impl ConnectionStore {
    /// Creates a store backed by the file at `path`, which may not exist yet.
    #[must_use]
    pub fn new(path: PathBuf, secrets: Box<dyn SecretStore>) -> Self {
        Self {
            path,
            secrets,
            lock: Mutex::new(()),
        }
    }

    /// Returns the saved connections sorted by name.
    ///
    /// # Errors
    /// Fails when the file cannot be read or is not valid.
    pub fn list(&self) -> Result<Vec<ConnectionProfile>, CoreError> {
        let _guard = self.lock();
        let mut profiles = self.read()?;
        profiles.sort_by_key(|p| p.settings.name.to_lowercase());
        Ok(profiles)
    }

    /// Creates or updates a connection.
    ///
    /// # Errors
    /// Fails when the draft is invalid, refers to an unknown connection, or cannot be stored.
    /// The previous password is restored when the settings cannot be written.
    pub fn save(&self, draft: ConnectionDraft) -> Result<ConnectionProfile, CoreError> {
        let settings = draft.settings.normalized()?;
        let _guard = self.lock();
        let mut profiles = self.read()?;
        let index = match draft.id {
            Some(id) => Some(position(&profiles, id)?),
            None => None,
        };
        let id = draft.id.unwrap_or_else(ConnectionId::random);
        let previously_set = index.is_some_and(|i| profiles[i].has_password);
        let previous = if previously_set && draft.password != PasswordChange::Keep {
            self.secrets.get(id)?
        } else {
            None
        };

        let has_password = match &draft.password {
            PasswordChange::Keep => previously_set,
            PasswordChange::Set(password) => {
                self.secrets.set(id, password)?;
                true
            }
            PasswordChange::Clear => {
                if previously_set {
                    self.secrets.delete(id)?;
                }
                false
            }
        };
        let profile = ConnectionProfile {
            id,
            settings,
            has_password,
        };
        match index {
            Some(i) => profiles[i] = profile.clone(),
            None => profiles.push(profile.clone()),
        }

        if let Err(e) = self.write(&profiles) {
            if previously_set != has_password || previous.is_some() {
                self.restore_password(id, previous.as_ref());
            }
            return Err(e);
        }
        Ok(profile)
    }

    /// Deletes a connection and its password.
    ///
    /// # Errors
    /// Fails when the connection is unknown or the storage cannot be written.
    pub fn delete(&self, id: ConnectionId) -> Result<(), CoreError> {
        let _guard = self.lock();
        let mut profiles = self.read()?;
        let index = position(&profiles, id)?;
        if profiles.remove(index).has_password {
            self.secrets.delete(id)?;
        }
        self.write(&profiles)
    }

    /// Returns what is needed to open a saved connection.
    ///
    /// # Errors
    /// Fails when the connection is unknown or its password cannot be read.
    pub fn credentials(
        &self,
        id: ConnectionId,
    ) -> Result<(ConnectionSettings, Option<Password>), CoreError> {
        let _guard = self.lock();
        let mut profiles = self.read()?;
        let index = position(&profiles, id)?;
        let profile = profiles.swap_remove(index);
        let password = if profile.has_password {
            self.secrets.get(id)?
        } else {
            None
        };
        Ok((profile.settings, password))
    }

    /// Returns the password a draft would connect with.
    ///
    /// # Errors
    /// Fails when the stored password cannot be read.
    pub fn resolve_password(&self, draft: &ConnectionDraft) -> Result<Option<Password>, CoreError> {
        match (&draft.password, draft.id) {
            (PasswordChange::Set(password), _) => Ok(Some(password.clone())),
            (PasswordChange::Keep, Some(id)) => Ok(self.credentials(id)?.1),
            (PasswordChange::Keep, None) | (PasswordChange::Clear, _) => Ok(None),
        }
    }

    // The guarded data is the file itself, so a poisoned lock is still usable.
    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn restore_password(&self, id: ConnectionId, previous: Option<&Password>) {
        let result = match previous {
            Some(password) => self.secrets.set(id, password),
            None => self.secrets.delete(id),
        };
        if let Err(e) = result {
            tracing::error!("could not restore the password of connection {id}: {e}");
        }
    }

    fn read(&self) -> Result<Vec<ConnectionProfile>, CoreError> {
        match fs::read(&self.path) {
            Ok(content) => Ok(serde_json::from_slice(&content)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    // Writes to a sibling file then renames it, so a crash never leaves a truncated file.
    fn write(&self, profiles: &[ConnectionProfile]) -> Result<(), CoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(profiles)?)?;
        fs::rename(&temporary, &self.path)?;
        Ok(())
    }
}

fn position(profiles: &[ConnectionProfile], id: ConnectionId) -> Result<usize, CoreError> {
    profiles
        .iter()
        .position(|p| p.id == id)
        .ok_or(CoreError::ConnectionNotFound(id))
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc};

    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;
    use crate::connection::SslMode;

    #[derive(Clone, Default)]
    struct MemorySecrets(Arc<Mutex<HashMap<ConnectionId, Password>>>);

    impl SecretStore for MemorySecrets {
        fn get(&self, id: ConnectionId) -> Result<Option<Password>, CoreError> {
            Ok(self.0.lock().unwrap().get(&id).cloned())
        }
        fn set(&self, id: ConnectionId, password: &Password) -> Result<(), CoreError> {
            self.0.lock().unwrap().insert(id, password.clone());
            Ok(())
        }
        fn delete(&self, id: ConnectionId) -> Result<(), CoreError> {
            self.0.lock().unwrap().remove(&id);
            Ok(())
        }
    }

    struct Fixture {
        dir: TempDir,
        secrets: MemorySecrets,
        store: ConnectionStore,
    }

    fn fixture() -> Fixture {
        let dir = TempDir::new().unwrap();
        let secrets = MemorySecrets::default();
        let path = dir.path().join("connections.json");
        let store = ConnectionStore::new(path, Box::new(secrets.clone()));
        Fixture {
            dir,
            secrets,
            store,
        }
    }

    fn draft(name: &str, password: PasswordChange) -> ConnectionDraft {
        ConnectionDraft {
            id: None,
            settings: ConnectionSettings {
                name: name.into(),
                host: "localhost".into(),
                port: 5432,
                database: "app".into(),
                user: "me".into(),
                ssl_mode: SslMode::Prefer,
                all_databases: false,
            },
            password,
        }
    }

    fn set(value: &str) -> PasswordChange {
        PasswordChange::Set(Password::new(value))
    }

    #[test]
    fn list_without_file_is_empty() {
        let f = fixture();

        let profiles = f.store.list().unwrap();

        assert_eq!(profiles, vec![]);
    }

    #[test]
    fn list_after_saves_is_sorted_by_name() {
        let f = fixture();
        f.store.save(draft("beta", PasswordChange::Clear)).unwrap();
        f.store.save(draft("Alpha", PasswordChange::Clear)).unwrap();

        let profiles = f.store.list().unwrap();

        let names: Vec<_> = profiles.iter().map(|p| p.settings.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "beta"]);
    }

    #[test]
    fn save_with_password_keeps_it_out_of_the_file() {
        let f = fixture();

        let profile = f.store.save(draft("db", set("hunter2"))).unwrap();

        let file = fs::read_to_string(f.dir.path().join("connections.json")).unwrap();
        assert!(!file.contains("hunter2"));
        assert!(profile.has_password);
        assert_eq!(
            f.secrets.get(profile.id).unwrap(),
            Some(Password::new("hunter2"))
        );
    }

    #[test]
    fn save_existing_with_keep_preserves_password() {
        let f = fixture();
        let saved = f.store.save(draft("db", set("hunter2"))).unwrap();
        let mut edit = draft("renamed", PasswordChange::Keep);
        edit.id = Some(saved.id);

        let updated = f.store.save(edit.clone()).unwrap();

        assert!(updated.has_password);
        assert_eq!(f.store.list().unwrap(), vec![updated]);
        assert_eq!(
            f.store.resolve_password(&edit).unwrap(),
            Some(Password::new("hunter2"))
        );
    }

    #[test]
    fn save_existing_with_clear_removes_password() {
        let f = fixture();
        let saved = f.store.save(draft("db", set("hunter2"))).unwrap();
        let mut edit = draft("db", PasswordChange::Clear);
        edit.id = Some(saved.id);

        let updated = f.store.save(edit).unwrap();

        assert!(!updated.has_password);
        assert_eq!(f.secrets.get(saved.id).unwrap(), None);
    }

    #[test]
    fn save_with_unknown_id_is_rejected() {
        let f = fixture();
        let mut edit = draft("db", set("x"));
        edit.id = Some(ConnectionId::random());

        let error = f.store.save(edit).unwrap_err();

        assert_eq!(error.code(), "connection.not_found");
        assert!(f.secrets.0.lock().unwrap().is_empty());
    }

    #[test]
    fn save_when_file_cannot_be_written_restores_previous_password() {
        let f = fixture();
        let saved = f.store.save(draft("db", set("old"))).unwrap();
        // A directory in place of the temporary file makes the write fail.
        fs::create_dir(f.dir.path().join("connections.json.tmp")).unwrap();
        let mut edit = draft("db", set("new"));
        edit.id = Some(saved.id);

        let error = f.store.save(edit).unwrap_err();

        assert_eq!(error.code(), "storage.error");
        assert_eq!(f.secrets.get(saved.id).unwrap(), Some(Password::new("old")));
    }

    #[test]
    fn save_with_corrupt_file_leaves_it_untouched() {
        let f = fixture();
        let path = f.dir.path().join("connections.json");
        fs::write(&path, "not json").unwrap();

        let error = f.store.save(draft("db", set("x"))).unwrap_err();

        assert_eq!(error.code(), "storage.corrupt");
        assert_eq!(fs::read_to_string(&path).unwrap(), "not json");
    }

    #[test]
    fn delete_removes_profile_and_password() {
        let f = fixture();
        let saved = f.store.save(draft("db", set("hunter2"))).unwrap();

        f.store.delete(saved.id).unwrap();

        assert_eq!(f.store.list().unwrap(), vec![]);
        assert_eq!(f.secrets.get(saved.id).unwrap(), None);
    }
}

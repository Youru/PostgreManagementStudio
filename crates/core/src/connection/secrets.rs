use keyring::{Entry, Error};

use super::{ConnectionId, Password};
use crate::CoreError;

/// Where connection passwords are kept.
pub trait SecretStore: Send + Sync {
    /// Returns the password, if there is one.
    ///
    /// # Errors
    /// Fails when the underlying storage cannot be read.
    fn get(&self, id: ConnectionId) -> Result<Option<Password>, CoreError>;

    /// Creates or replaces the password.
    ///
    /// # Errors
    /// Fails when the underlying storage cannot be written.
    fn set(&self, id: ConnectionId, password: &Password) -> Result<(), CoreError>;

    /// Removes the password; does nothing when there is none.
    ///
    /// # Errors
    /// Fails when the underlying storage cannot be written.
    fn delete(&self, id: ConnectionId) -> Result<(), CoreError>;
}

/// Passwords in the OS keyring: Windows Credential Manager or Linux Secret Service.
///
/// Calls block, so run them outside the async executor.
pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    /// Creates a store whose entries are grouped under `service`.
    #[must_use]
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, id: ConnectionId) -> Result<Entry, CoreError> {
        Ok(Entry::new(&self.service, &id.to_string())?)
    }
}

impl SecretStore for KeyringSecretStore {
    fn get(&self, id: ConnectionId) -> Result<Option<Password>, CoreError> {
        match self.entry(id)?.get_password() {
            Ok(value) => Ok(Some(Password::new(value))),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn set(&self, id: ConnectionId, password: &Password) -> Result<(), CoreError> {
        Ok(self.entry(id)?.set_password(password.expose())?)
    }

    fn delete(&self, id: ConnectionId) -> Result<(), CoreError> {
        match self.entry(id)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

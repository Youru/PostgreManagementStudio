use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use tokio_postgres::Client;

use super::{ConnectionId, ConnectionSettings, Password, client};
use crate::CoreError;

/// Connections currently open, one client for each.
#[derive(Default)]
pub struct Sessions {
    clients: Mutex<HashMap<ConnectionId, Arc<Client>>>,
}

impl Sessions {
    /// Opens a connection, replacing the previous one with the same id.
    ///
    /// # Errors
    /// Fails when the server cannot be reached or refuses the connection.
    pub async fn open(
        &self,
        id: ConnectionId,
        settings: ConnectionSettings,
        password: Option<&Password>,
    ) -> Result<(), CoreError> {
        let client = client::open(settings, password).await?;
        self.lock().insert(id, Arc::new(client));
        Ok(())
    }

    /// Closes a connection once its running queries are done.
    pub fn close(&self, id: ConnectionId) {
        self.lock().remove(&id);
    }

    /// Returns the client of an open connection.
    ///
    /// # Errors
    /// Returns [`CoreError::ConnectionClosed`] when it was never opened, or was lost.
    pub fn client(&self, id: ConnectionId) -> Result<Arc<Client>, CoreError> {
        self.lock()
            .get(&id)
            .filter(|client| !client.is_closed())
            .cloned()
            .ok_or(CoreError::ConnectionClosed)
    }

    // The map stays consistent whatever happens to a holder of the lock.
    fn lock(&self) -> MutexGuard<'_, HashMap<ConnectionId, Arc<Client>>> {
        self.clients.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

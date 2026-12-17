use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use postgres_native_tls::MakeTlsConnector;
use serde::Deserialize;
use specta::Type;
use tokio_postgres::Client;
use uuid::Uuid;

use super::{ConnectionSettings, Password, client};
use crate::CoreError;

const CANCEL_TIMEOUT: Duration = Duration::from_secs(10);

/// Identifier of an open session, chosen by the caller. A saved connection can have several
/// sessions, so that a long query or a transaction does not get in the way of the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Type)]
#[serde(transparent)]
pub struct SessionId(#[specta(type = String)] Uuid);

impl SessionId {
    /// Creates a random identifier.
    #[must_use]
    pub fn random() -> Self {
        Self(Uuid::new_v4())
    }
}

/// Sessions currently open, one client for each.
#[derive(Default)]
pub struct Sessions {
    sessions: Mutex<HashMap<SessionId, Session>>,
}

struct Session {
    client: Arc<Client>,
    tls: MakeTlsConnector,
}

impl Sessions {
    /// Opens a session, replacing the previous one with the same id.
    ///
    /// # Errors
    /// Fails when the server cannot be reached or refuses the connection.
    pub async fn open(
        &self,
        id: SessionId,
        settings: ConnectionSettings,
        password: Option<&Password>,
    ) -> Result<(), CoreError> {
        let (client, tls) = client::open(settings, password).await?;
        let client = Arc::new(client);
        self.lock().insert(id, Session { client, tls });
        Ok(())
    }

    /// Closes a session once its running queries are done.
    pub fn close(&self, id: SessionId) {
        self.lock().remove(&id);
    }

    /// Returns the client of an open session.
    ///
    /// # Errors
    /// Returns [`CoreError::ConnectionClosed`] when it was never opened, or was lost.
    pub fn client(&self, id: SessionId) -> Result<Arc<Client>, CoreError> {
        self.lock()
            .get(&id)
            .filter(|session| !session.client.is_closed())
            .map(|session| Arc::clone(&session.client))
            .ok_or(CoreError::ConnectionClosed)
    }

    /// Asks the server to stop what the session is running, if anything. The query then
    /// fails by itself, unless it finished in the meantime.
    ///
    /// # Errors
    /// Fails when the session is not open, or the server cannot be reached.
    pub async fn cancel(&self, id: SessionId) -> Result<(), CoreError> {
        let (token, tls) = self
            .lock()
            .get(&id)
            .map(|session| (session.client.cancel_token(), session.tls.clone()))
            .ok_or(CoreError::ConnectionClosed)?;
        tokio::time::timeout(CANCEL_TIMEOUT, token.cancel_query(tls))
            .await
            .map_err(|_| CoreError::Timeout)??;
        Ok(())
    }

    // The map stays consistent whatever happens to a holder of the lock.
    fn lock(&self) -> MutexGuard<'_, HashMap<SessionId, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

//! Connection profiles: model, storage and connectivity test.

mod client;
mod model;
mod secrets;
mod store;

pub use client::{ServerInfo, test_connection};
pub use model::{
    ConnectionDraft, ConnectionId, ConnectionProfile, ConnectionSettings, Password, PasswordChange,
    SslMode,
};
pub use secrets::{KeyringSecretStore, SecretStore};
pub use store::ConnectionStore;

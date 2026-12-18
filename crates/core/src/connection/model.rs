use std::fmt;

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::CoreError;

/// Identifier of a saved connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(transparent)]
pub struct ConnectionId(#[specta(type = String)] Uuid);

impl ConnectionId {
    /// Creates a random identifier.
    #[must_use]
    pub fn random() -> Self {
        Self(Uuid::new_v4())
    }
}

impl fmt::Display for ConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Encryption policy, with the same meaning as libpq's `sslmode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode {
    /// Never encrypt.
    Disable,
    /// Encrypt when the server supports it, without checking its certificate.
    Prefer,
    /// Always encrypt, without checking the server certificate.
    Require,
    /// Always encrypt, and check the certificate and the host name.
    VerifyFull,
}

/// Everything needed to reach a database, except the password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSettings {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub ssl_mode: SslMode,
    /// Shows every database of the server, not only `database`, which is opened first.
    #[serde(default)]
    pub all_databases: bool,
}

impl ConnectionSettings {
    /// Trims the text fields and checks that the required ones are filled in.
    ///
    /// # Errors
    /// Returns [`CoreError::InvalidConnection`] naming the first invalid field.
    pub fn normalized(self) -> Result<Self, CoreError> {
        let settings = Self {
            name: self.name.trim().to_owned(),
            host: self.host.trim().to_owned(),
            database: self.database.trim().to_owned(),
            user: self.user.trim().to_owned(),
            ..self
        };
        let checks = [
            (settings.name.is_empty(), "name is required"),
            (settings.host.is_empty(), "host is required"),
            (settings.port == 0, "port is required"),
            (settings.database.is_empty(), "database is required"),
            (settings.user.is_empty(), "user is required"),
        ];
        match checks.into_iter().find(|(invalid, _)| *invalid) {
            Some((_, reason)) => Err(CoreError::InvalidConnection(reason)),
            None => Ok(settings),
        }
    }
}

/// A saved connection. The password itself is never part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    pub id: ConnectionId,
    pub settings: ConnectionSettings,
    pub has_password: bool,
}

/// A password whose `Debug` output is redacted so it cannot end up in logs.
#[derive(Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(transparent)]
pub struct Password(String);

impl Password {
    /// Wraps a clear-text password.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Gives access to the clear-text value.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(***)")
    }
}

/// What to do with the stored password.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum PasswordChange {
    Keep,
    Set(Password),
    Clear,
}

/// Form content: a new connection (`id` is `None`) or changes to a saved one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionDraft {
    pub id: Option<ConnectionId>,
    pub settings: ConnectionSettings,
    pub password: PasswordChange,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn settings() -> ConnectionSettings {
        ConnectionSettings {
            name: "  Local ".into(),
            host: " localhost ".into(),
            port: 5432,
            database: "app".into(),
            user: "me".into(),
            ssl_mode: SslMode::Prefer,
            all_databases: false,
        }
    }

    #[test]
    fn normalized_with_padded_fields_trims_them() {
        let result = settings().normalized().unwrap();

        assert_eq!(result.name, "Local");
        assert_eq!(result.host, "localhost");
    }

    #[test]
    fn normalized_with_blank_host_is_rejected() {
        let blank = ConnectionSettings {
            host: "  ".into(),
            ..settings()
        };

        let error = blank.normalized().unwrap_err();

        assert_eq!(error.code(), "connection.invalid");
    }

    #[test]
    fn debug_of_a_password_hides_its_value() {
        let change = PasswordChange::Set(Password::new("hunter2"));

        let output = format!("{change:?}");

        assert!(!output.contains("hunter2"));
    }
}

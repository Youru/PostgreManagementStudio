//! Domain logic of `PostgreManagementStudio`, independent of the Tauri shell.

pub mod connection;
pub mod error;
pub mod export;
pub mod history;
pub mod import;
pub mod query;
pub mod schema;
pub mod table;

pub use error::CoreError;

/// Version of the core crate, exposed to the UI.
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn version_when_called_matches_cargo_version() {
        let result = version();

        assert_eq!(result, env!("CARGO_PKG_VERSION"));
    }
}

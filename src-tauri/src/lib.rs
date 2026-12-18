mod commands;
mod error;

use pgv_core::{
    connection::{ConnectionStore, KeyringSecretStore, Sessions},
    history::HistoryStore,
};
use tauri::Manager;
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands};

/// Builds and runs the Tauri application.
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    if let Err(e) = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::export::Transfers::default())
        .invoke_handler(ipc().invoke_handler())
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("connections.json");
            let secrets = KeyringSecretStore::new(app.config().identifier.clone());
            app.manage(ConnectionStore::new(path, Box::new(secrets)));
            app.manage(HistoryStore::new(
                app.path().app_data_dir()?.join("history"),
            ));
            app.manage(Sessions::default());
            Ok(())
        })
        .run(tauri::generate_context!())
    {
        tracing::error!("failed to run application: {e}");
        std::process::exit(1);
    }
}

/// Every command exposed to the front-end; also the source of the TypeScript bindings.
fn ipc() -> Builder<tauri::Wry> {
    Builder::new()
        .error_handling(ErrorHandlingMode::Throw)
        .commands(collect_commands![
            commands::connection::list_connections,
            commands::connection::save_connection,
            commands::connection::delete_connection,
            commands::connection::test_connection,
            commands::connection::open_session,
            commands::connection::close_session,
            commands::schema::load_schema,
            commands::schema::list_databases,
            commands::query::run_query,
            commands::query::cancel_query,
            commands::table::read_table,
            commands::table::save_table,
            commands::export::export_query,
            commands::export::transfer_progress,
            commands::export::cancel_transfer,
            commands::import::preview_import,
            commands::import::import_rows,
            commands::import::run_script,
            commands::history::list_history,
            commands::history::record_history,
            commands::history::clear_history,
        ])
}

#[cfg(test)]
mod tests {
    /// Regenerates `src/shared/api/bindings.ts`.
    #[test]
    fn export_bindings_writes_typescript_file() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/shared/api/bindings.ts");

        super::ipc()
            .export(specta_typescript::Typescript::default(), path)
            .unwrap();
    }
}

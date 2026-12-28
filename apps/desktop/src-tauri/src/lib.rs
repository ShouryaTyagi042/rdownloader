//! Tauri wiring for RDownloader.
//!
//! This crate stays thin: it builds the application state from
//! `rdownloader-core`, registers commands, and owns shutdown. Domain logic
//! belongs in the core crate.

mod commands;
mod state;

use tauri::{Manager, RunEvent};
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Builds and runs the application. Blocks until the app exits.
pub fn run() {
    init_tracing();

    let app = tauri::Builder::default()
        .setup(|app| {
            let state = tauri::async_runtime::block_on(AppState::initialise(app.handle()))?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::app_info])
        .build(tauri::generate_context!())
        .expect("failed to build the RDownloader application");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = handle.try_state::<AppState>() {
                tauri::async_runtime::block_on(state.shutdown());
            }
            tracing::info!("shutdown complete");
        }
    });
}

fn init_tracing() {
    let filter = EnvFilter::try_from_env("RDOWNLOADER_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,rdownloader=debug,rdownloader_core=debug"));
    // Logs go to stderr; ignore the error if a subscriber is already set.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

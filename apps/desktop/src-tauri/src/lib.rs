//! Tauri wiring for RDownloader.
//!
//! This crate stays thin: it builds the application state from
//! `rdownloader-core`, registers commands, forwards manager events to the UI,
//! and owns shutdown. Domain logic belongs in the core crate.

mod commands;
mod state;
mod thumbs;

use rdownloader_core::ManagerEvent;
use rdownloader_core::ipc::{ProgressEvent, events};
use rdownloader_core::library::LibraryEvent;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime};
use tokio::sync::broadcast::error::RecvError;
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Builds and runs the application. Blocks until the app exits.
pub fn run() {
    init_tracing();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(thumbs::SCHEME, thumbs::handle)
        .setup(|app| {
            let state = tauri::async_runtime::block_on(AppState::initialise(app.handle()))?;
            tauri::async_runtime::spawn(forward_events(
                app.handle().clone(),
                state.manager.subscribe(),
            ));
            tauri::async_runtime::spawn(forward_library_events(
                app.handle().clone(),
                state.library.subscribe(),
            ));
            tauri::async_runtime::spawn(exit_on_signal(app.handle().clone()));
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_downloads,
            commands::add_download,
            commands::pause_download,
            commands::resume_download,
            commands::cancel_download,
            commands::retry_download,
            commands::engine_health,
            commands::global_stats,
            commands::get_engine_settings,
            commands::update_engine_settings,
            commands::get_slow_mode,
            commands::set_slow_mode,
            commands::remove_download,
            commands::pause_all,
            commands::resume_all,
            commands::move_download,
            commands::open_download,
            commands::reveal_download,
            commands::open_source_page,
            commands::extract_media,
            commands::media_health,
            commands::import_playlist,
            commands::list_playlists,
            commands::get_playlist,
            commands::download_playlist,
            commands::get_playlist_defaults,
            commands::update_playlist_defaults,
            commands::list_library,
            commands::get_library_item,
            commands::set_library_category,
            commands::rescan_library,
            commands::get_library_settings,
            commands::update_library_settings,
            commands::get_automation_settings,
            commands::update_automation_settings,
            commands::automation_status,
            commands::list_rules,
            commands::save_rule,
            commands::delete_rule,
            commands::reorder_rules,
            commands::list_schedules,
            commands::save_schedule,
            commands::delete_schedule,
        ])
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

/// Relays manager events to the webview.
async fn forward_events<R: Runtime>(
    app: AppHandle<R>,
    mut rx: tokio::sync::broadcast::Receiver<ManagerEvent>,
) {
    loop {
        let result = match rx.recv().await {
            Ok(ManagerEvent::Task(task)) => app.emit(events::TASK, task),
            Ok(ManagerEvent::Progress { updates, stats }) => {
                app.emit(events::PROGRESS, ProgressEvent { updates, stats })
            }
            Ok(ManagerEvent::Engine(health)) => app.emit(events::ENGINE, health),
            Ok(ManagerEvent::Removed(id)) => app.emit(events::REMOVED, id),
            Ok(ManagerEvent::Automation(status)) => app.emit(events::AUTOMATION, status),
            Err(RecvError::Lagged(skipped)) => {
                tracing::debug!(skipped, "UI event relay lagged");
                continue;
            }
            Err(RecvError::Closed) => break,
        };
        if let Err(e) = result {
            tracing::warn!(error = %e, "could not emit event to the UI");
        }
    }
}

/// Relays library changes to the webview.
async fn forward_library_events<R: Runtime>(
    app: AppHandle<R>,
    mut rx: tokio::sync::broadcast::Receiver<LibraryEvent>,
) {
    loop {
        match rx.recv().await {
            Ok(LibraryEvent::Changed(id)) => {
                if let Err(e) = app.emit(events::LIBRARY, id) {
                    tracing::warn!(error = %e, "could not emit library event");
                }
            }
            Err(RecvError::Lagged(_)) => {
                let _ = app.emit(events::LIBRARY, None::<String>);
            }
            Err(RecvError::Closed) => break,
        }
    }
}

/// Routes SIGTERM / Ctrl-C through the normal exit path so the engine is
/// stopped cleanly and progress is saved.
async fn exit_on_signal<R: Runtime>(app: AppHandle<R>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut term) = signal(SignalKind::terminate()) else {
            return;
        };
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    {
        if tokio::signal::ctrl_c().await.is_err() {
            return;
        }
    }
    tracing::info!("termination signal received; exiting");
    app.exit(0);
}

fn init_tracing() {
    let filter = EnvFilter::try_from_env("RDOWNLOADER_LOG").unwrap_or_else(|_| {
        EnvFilter::new(
            "info,rdownloader=debug,rdownloader_core=debug,rdownloader_engine_aria2=debug",
        )
    });
    // Logs go to stderr; ignore the error if a subscriber is already set.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
    // Panics are logged before the default handler runs, so a crash leaves
    // a trace; the session marker triggers recovery on the next start.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "RDownloader panicked");
        default_hook(info);
    }));
}

//! Tauri commands. Each one is a thin adapter over `rdownloader-core`.
//!
//! Commands are generic over the Tauri runtime so tests can drive them
//! through Tauri's mock runtime with real IPC requests.

use rdownloader_core::automation::{
    AutomationSettings, AutomationStatus, BandwidthSchedule, DownloadRule,
};
use rdownloader_core::download::{
    AddDownloadRequest, DownloadId, DownloadTask, GlobalStats, QueuePosition,
};
use rdownloader_core::engine::EngineHealth;
use rdownloader_core::engine_settings::{EngineSettings, SlowMode};
use rdownloader_core::ipc::{AppInfo, IpcError, IpcErrorCode};
use rdownloader_core::library::{
    Category, LibraryItem, LibraryPage, LibraryQuery, LibrarySettings,
};
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_opener::OpenerExt;

use crate::state::AppState;

type CommandResult<T> = Result<T, IpcError>;

#[tauri::command]
pub async fn app_info<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> CommandResult<AppInfo> {
    let package = app.package_info();
    Ok(AppInfo {
        name: package.name.clone(),
        version: package.version.to_string(),
        database_path: state.db.path().display().to_string(),
        schema_version: state.db.schema_version().await?,
    })
}

#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> CommandResult<Vec<DownloadTask>> {
    Ok(state.manager.list().await?)
}

#[tauri::command]
pub async fn add_download(
    state: State<'_, AppState>,
    request: AddDownloadRequest,
) -> CommandResult<DownloadTask> {
    Ok(state.manager.add(request).await?)
}

#[tauri::command]
pub async fn pause_download(
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<DownloadTask> {
    Ok(state.manager.pause(id).await?)
}

#[tauri::command]
pub async fn resume_download(
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<DownloadTask> {
    Ok(state.manager.resume(id).await?)
}

#[tauri::command]
pub async fn cancel_download(
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<DownloadTask> {
    Ok(state.manager.cancel(id).await?)
}

#[tauri::command]
pub async fn retry_download(
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<DownloadTask> {
    Ok(state.manager.retry(id).await?)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri injects `State` by value
pub fn engine_health(state: State<'_, AppState>) -> EngineHealth {
    state.manager.health()
}

#[tauri::command]
pub async fn global_stats(state: State<'_, AppState>) -> CommandResult<GlobalStats> {
    Ok(state.manager.global_stats().await?)
}

#[tauri::command]
pub async fn get_engine_settings(state: State<'_, AppState>) -> CommandResult<EngineSettings> {
    Ok(state.manager.engine_settings().await?)
}

#[tauri::command]
pub async fn update_engine_settings(
    state: State<'_, AppState>,
    settings: EngineSettings,
) -> CommandResult<EngineSettings> {
    Ok(state.manager.update_engine_settings(settings).await?)
}

#[tauri::command]
pub async fn get_slow_mode(state: State<'_, AppState>) -> CommandResult<SlowMode> {
    Ok(state.manager.slow_mode().await?)
}

#[tauri::command]
pub async fn set_slow_mode(
    state: State<'_, AppState>,
    slow_mode: SlowMode,
) -> CommandResult<SlowMode> {
    Ok(state.manager.set_slow_mode(slow_mode).await?)
}

/// Extracts a playlist URL and stores its entries.
#[tauri::command]
pub async fn import_playlist(
    state: State<'_, AppState>,
    url: String,
    refresh: Option<bool>,
) -> CommandResult<rdownloader_core::playlist::PlaylistView> {
    Ok(state
        .manager
        .import_playlist(&url, refresh.unwrap_or(false))
        .await?)
}

#[tauri::command]
pub async fn list_playlists(
    state: State<'_, AppState>,
) -> CommandResult<Vec<rdownloader_core::playlist::PlaylistSummary>> {
    Ok(state.manager.playlists().await?)
}

#[tauri::command]
pub async fn get_playlist(
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<rdownloader_core::playlist::PlaylistView> {
    Ok(state.manager.playlist(&id).await?)
}

/// Queues some or all entries; reports queued, skipped and failed entries.
#[tauri::command]
pub async fn download_playlist(
    state: State<'_, AppState>,
    request: rdownloader_core::playlist::PlaylistDownloadRequest,
) -> CommandResult<rdownloader_core::playlist::PlaylistDownloadResult> {
    Ok(state.manager.download_playlist(request).await?)
}

#[tauri::command]
pub async fn get_playlist_defaults(
    state: State<'_, AppState>,
) -> CommandResult<rdownloader_core::playlist::PlaylistDefaults> {
    Ok(state.manager.playlist_defaults().await?)
}

#[tauri::command]
pub async fn update_playlist_defaults(
    state: State<'_, AppState>,
    defaults: rdownloader_core::playlist::PlaylistDefaults,
) -> CommandResult<rdownloader_core::playlist::PlaylistDefaults> {
    Ok(state.manager.update_playlist_defaults(defaults).await?)
}

/// The library view: matching items, counts, recent additions.
#[tauri::command]
pub async fn list_library(
    state: State<'_, AppState>,
    query: Option<LibraryQuery>,
) -> CommandResult<LibraryPage> {
    Ok(state.library.list(&query.unwrap_or_default()).await?)
}

#[tauri::command]
pub async fn get_library_item(
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<LibraryItem> {
    Ok(state.library.item(id).await?)
}

/// Sets the item's category; `null` returns to the automatic one.
#[tauri::command]
pub async fn set_library_category(
    state: State<'_, AppState>,
    id: DownloadId,
    category: Option<Category>,
) -> CommandResult<LibraryItem> {
    Ok(state.library.set_category(id, category).await?)
}

/// Processes failed and missing items again; returns how many.
#[tauri::command]
pub async fn rescan_library(state: State<'_, AppState>) -> CommandResult<u32> {
    Ok(state.library.rescan().await?)
}

#[tauri::command]
pub async fn get_library_settings(state: State<'_, AppState>) -> CommandResult<LibrarySettings> {
    Ok(state.library.settings().await?)
}

#[tauri::command]
pub async fn update_library_settings(
    state: State<'_, AppState>,
    settings: LibrarySettings,
) -> CommandResult<LibrarySettings> {
    Ok(state.library.update_settings(settings).await?)
}

#[tauri::command]
pub async fn get_automation_settings(
    state: State<'_, AppState>,
) -> CommandResult<AutomationSettings> {
    Ok(state.manager.automation_settings().await?)
}

#[tauri::command]
pub async fn update_automation_settings(
    state: State<'_, AppState>,
    settings: AutomationSettings,
) -> CommandResult<AutomationSettings> {
    Ok(state.manager.update_automation_settings(settings).await?)
}

/// Network, disk, schedule and recovery status.
#[tauri::command]
pub async fn automation_status(state: State<'_, AppState>) -> CommandResult<AutomationStatus> {
    Ok(state.manager.automation_status().await?)
}

/// Download rules in evaluation order.
#[tauri::command]
pub async fn list_rules(state: State<'_, AppState>) -> CommandResult<Vec<DownloadRule>> {
    Ok(state.manager.rules().await?)
}

/// Creates (empty id) or updates a rule.
#[tauri::command]
pub async fn save_rule(
    state: State<'_, AppState>,
    rule: DownloadRule,
) -> CommandResult<DownloadRule> {
    Ok(state.manager.save_rule(rule).await?)
}

#[tauri::command]
pub async fn delete_rule(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.manager.delete_rule(&id).await?)
}

#[tauri::command]
pub async fn reorder_rules(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> CommandResult<Vec<DownloadRule>> {
    Ok(state.manager.reorder_rules(ids).await?)
}

#[tauri::command]
pub async fn list_schedules(state: State<'_, AppState>) -> CommandResult<Vec<BandwidthSchedule>> {
    Ok(state.manager.schedules().await?)
}

/// Creates (empty id) or updates a bandwidth schedule.
#[tauri::command]
pub async fn save_schedule(
    state: State<'_, AppState>,
    schedule: BandwidthSchedule,
) -> CommandResult<BandwidthSchedule> {
    Ok(state.manager.save_schedule(schedule).await?)
}

#[tauri::command]
pub async fn delete_schedule(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.manager.delete_schedule(&id).await?)
}

/// Reads formats, subtitles and playlist entries for a media page.
#[tauri::command]
pub async fn extract_media(
    state: State<'_, AppState>,
    url: String,
) -> CommandResult<rdownloader_core::media::MediaExtractionResult> {
    Ok(state.manager.extract(&url).await?)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri injects `State` by value
pub fn media_health(state: State<'_, AppState>) -> EngineHealth {
    state.manager.media_health()
}

#[tauri::command]
pub async fn remove_download(state: State<'_, AppState>, id: DownloadId) -> CommandResult<()> {
    Ok(state.manager.remove(id).await?)
}

#[tauri::command]
pub async fn pause_all(state: State<'_, AppState>) -> CommandResult<u32> {
    Ok(state.manager.pause_all().await?)
}

#[tauri::command]
pub async fn resume_all(state: State<'_, AppState>) -> CommandResult<u32> {
    Ok(state.manager.resume_all().await?)
}

#[tauri::command]
pub async fn move_download(
    state: State<'_, AppState>,
    id: DownloadId,
    position: QueuePosition,
) -> CommandResult<DownloadTask> {
    Ok(state.manager.move_in_queue(id, position).await?)
}

/// Opens a completed download with its default app. Takes an id, never a
/// path, so the page can't open arbitrary files.
#[tauri::command]
pub async fn open_download<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<()> {
    let path = state.manager.completed_file(id).await?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| IpcError::internal(format!("could not open the file: {e}")))
}

/// Shows a completed download in Finder (Explorer on Windows).
#[tauri::command]
pub async fn reveal_download<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<()> {
    let path = state.manager.completed_file(id).await?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| IpcError::internal(format!("could not reveal the file: {e}")))
}

/// Opens the web page a download came from in the default browser. Takes an
/// id, never a URL, so the page can only open addresses already recorded
/// (which are always http or https).
#[tauri::command]
pub async fn open_source_page<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    id: DownloadId,
) -> CommandResult<()> {
    let Some(page) = state.manager.get(id).await?.page_url else {
        return Err(IpcError {
            code: IpcErrorCode::NotFound,
            ..IpcError::internal("No web page was recorded for this download.")
        });
    };
    app.opener()
        .open_url(page, None::<&str>)
        .map_err(|e| IpcError::internal(format!("could not open the page: {e}")))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rdownloader_core::engine_settings::EngineSettings;
    use rdownloader_core::{Database, DownloadManager};
    use rdownloader_engine_aria2::{Aria2Config, Aria2Engine};
    use serde_json::{Value, json};
    use tauri::WebviewWindow;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{
        INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
    };
    use tauri::webview::InvokeRequest;

    use super::*;

    struct Fixture {
        _dir: tempfile::TempDir,
        db_path: std::path::PathBuf,
        webview: WebviewWindow<MockRuntime>,
    }

    /// A mock-runtime app with real state. The engine points at a missing
    /// aria2c, so it reports unavailable and downloads stay queued: the IPC
    /// layer is exercised without network access or external binaries.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let downloads = dir.path().join("downloads");
        std::fs::create_dir(&downloads).unwrap();
        let (db, manager, library) = tauri::async_runtime::block_on(async {
            let db = Database::open(&db_path).await.unwrap();
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let engine = Aria2Engine::start(
                Aria2Config {
                    binary: Some(dir.path().join("missing-aria2c")),
                    run_dir: dir.path().join("run"),
                    download_dir: downloads.clone(),
                },
                EngineSettings::default(),
                tx,
            );
            let manager = DownloadManager::new(db.clone(), Arc::new(engine), downloads);
            manager.start(rx);
            let library = rdownloader_core::library::LibraryService::new(
                db.clone(),
                manager.clone(),
                Arc::new(rdownloader_media::FfmpegProber::with_paths(None, None)),
                dir.path().join("thumbs"),
            );
            library.start();
            (db, manager, library)
        });

        let app = mock_builder()
            .manage(AppState {
                db,
                manager,
                library,
                session: std::sync::Mutex::new(None),
                bridge: tokio::sync::Mutex::new(None),
            })
            .invoke_handler(tauri::generate_handler![
                app_info,
                list_downloads,
                add_download,
                pause_download,
                get_engine_settings,
                update_engine_settings,
                get_slow_mode,
                set_slow_mode,
                remove_download,
                pause_all,
                resume_all,
                move_download,
                open_download,
                open_source_page,
                extract_media,
                import_playlist,
                list_playlists,
                get_playlist,
                download_playlist,
                get_playlist_defaults,
                update_playlist_defaults,
                list_library,
                get_library_item,
                set_library_category,
                rescan_library,
                get_library_settings,
                update_library_settings,
                get_automation_settings,
                update_automation_settings,
                automation_status,
                list_rules,
                save_rule,
                delete_rule,
                reorder_rules,
                list_schedules,
                save_schedule,
                delete_schedule,
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        Fixture {
            _dir: dir,
            db_path,
            webview,
        }
    }

    fn invoke(
        webview: &WebviewWindow<MockRuntime>,
        cmd: &str,
        args: Value,
    ) -> Result<Value, Value> {
        get_ipc_response(
            webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|r| r.deserialize::<Value>().unwrap())
    }

    #[test]
    fn app_info_round_trips_over_ipc() {
        let f = fixture();
        let info = invoke(&f.webview, "app_info", json!({})).unwrap();
        assert_eq!(
            info["schemaVersion"],
            rdownloader_core::db::MIGRATOR
                .iter()
                .map(|m| m.version)
                .max()
                .unwrap()
        );
        assert_eq!(info["databasePath"], f.db_path.display().to_string());
    }

    #[test]
    fn add_and_list_downloads_over_ipc() {
        let f = fixture();
        let task = invoke(
            &f.webview,
            "add_download",
            json!({ "request": { "url": "https://example.com/file.zip", "filename": "file.zip" } }),
        )
        .unwrap();
        assert_eq!(task["status"], "queued");
        assert_eq!(task["filename"], "file.zip");
        assert_eq!(task["id"].as_str().unwrap().len(), 36);

        let list = invoke(&f.webview, "list_downloads", json!({})).unwrap();
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["id"], task["id"]);

        let paused = invoke(&f.webview, "pause_download", json!({ "id": task["id"] })).unwrap();
        assert_eq!(paused["status"], "paused");
        assert_eq!(paused["byUser"], true);
    }

    #[test]
    fn validation_errors_carry_a_machine_code() {
        let f = fixture();
        let err = invoke(
            &f.webview,
            "add_download",
            json!({ "request": { "url": "file:///etc/passwd" } }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "VALIDATION");
    }

    #[test]
    fn unknown_ids_are_not_found() {
        let f = fixture();
        let err = invoke(
            &f.webview,
            "pause_download",
            json!({ "id": "00000000-0000-4000-8000-000000000000" }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "NOT_FOUND");
    }

    #[test]
    fn queue_commands_over_ipc() {
        let f = fixture();
        let a = invoke(
            &f.webview,
            "add_download",
            json!({ "request": { "url": "https://example.com/a" } }),
        )
        .unwrap();
        let b = invoke(
            &f.webview,
            "add_download",
            json!({ "request": { "url": "https://example.com/b" } }),
        )
        .unwrap();

        let moved = invoke(
            &f.webview,
            "move_download",
            json!({ "id": b["id"], "position": "front" }),
        )
        .unwrap();
        assert!(moved["priority"].as_i64() > a["priority"].as_i64());

        assert_eq!(invoke(&f.webview, "pause_all", json!({})).unwrap(), 2);
        assert_eq!(invoke(&f.webview, "resume_all", json!({})).unwrap(), 2);

        let err = invoke(&f.webview, "remove_download", json!({ "id": a["id"] })).unwrap_err();
        assert_eq!(err["code"], "VALIDATION");
    }

    #[test]
    fn open_refuses_downloads_that_are_not_finished() {
        let f = fixture();
        let a = invoke(
            &f.webview,
            "add_download",
            json!({ "request": { "url": "https://example.com/a" } }),
        )
        .unwrap();
        let err = invoke(&f.webview, "open_download", json!({ "id": a["id"] })).unwrap_err();
        assert_eq!(err["code"], "INVALID_STATE");
    }

    #[test]
    fn extraction_errors_carry_a_reason() {
        let f = fixture();
        // The fixture has no extractor configured.
        let err = invoke(
            &f.webview,
            "extract_media",
            json!({ "url": "https://video.example/watch?v=1" }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "EXTRACTION");
        assert_eq!(err["reason"], "toolMissing");
        let bad = invoke(
            &f.webview,
            "extract_media",
            json!({ "url": "file:///etc/passwd" }),
        )
        .unwrap_err();
        assert_eq!(bad["code"], "VALIDATION");
    }

    #[test]
    fn playlist_commands_over_ipc() {
        let f = fixture();
        assert_eq!(
            invoke(&f.webview, "list_playlists", json!({})).unwrap(),
            json!([])
        );
        let missing = invoke(&f.webview, "get_playlist", json!({ "id": "nope" })).unwrap_err();
        assert_eq!(missing["code"], "NOT_FOUND");
        let no_tool = invoke(
            &f.webview,
            "import_playlist",
            json!({ "url": "https://video.example/playlist?list=1" }),
        )
        .unwrap_err();
        assert_eq!(no_tool["reason"], "toolMissing");

        let mut defaults = invoke(&f.webview, "get_playlist_defaults", json!({})).unwrap();
        assert_eq!(defaults["nameTemplate"], "{index} - {title}");
        defaults["profile"] = json!("max720");
        let saved = invoke(
            &f.webview,
            "update_playlist_defaults",
            json!({ "defaults": defaults }),
        )
        .unwrap();
        assert_eq!(saved["profile"], "max720");
        defaults["nameTemplate"] = json!("../{title}");
        let bad = invoke(
            &f.webview,
            "update_playlist_defaults",
            json!({ "defaults": defaults }),
        )
        .unwrap_err();
        assert_eq!(bad["code"], "VALIDATION");
    }

    #[test]
    fn library_commands_over_ipc() {
        let f = fixture();
        let page = invoke(
            &f.webview,
            "list_library",
            json!({ "query": { "search": "x" } }),
        )
        .unwrap();
        assert_eq!(page["total"], 0);
        assert_eq!(page["counts"]["all"], 0);
        assert_eq!(page["toolsAvailable"], false);
        let page = invoke(&f.webview, "list_library", json!({})).unwrap();
        assert_eq!(page["items"], json!([]));
        let missing = invoke(
            &f.webview,
            "set_library_category",
            json!({ "id": "6f1c2a8e-3b4d-4e5f-9a0b-1c2d3e4f5a6b", "category": "course" }),
        )
        .unwrap_err();
        assert_eq!(missing["code"], "NOT_FOUND");
        assert_eq!(invoke(&f.webview, "rescan_library", json!({})).unwrap(), 0);

        let settings = invoke(&f.webview, "get_library_settings", json!({})).unwrap();
        assert_eq!(
            settings,
            json!({ "organizeByCategory": false, "folders": {} })
        );
        let saved = invoke(
            &f.webview,
            "update_library_settings",
            json!({ "settings": { "organizeByCategory": true, "folders": { "video": "/Users/me/Movies" } } }),
        )
        .unwrap();
        assert_eq!(saved["folders"]["video"], "/Users/me/Movies");
        let bad = invoke(
            &f.webview,
            "update_library_settings",
            json!({ "settings": { "organizeByCategory": true, "folders": { "audio": "Music" } } }),
        )
        .unwrap_err();
        assert_eq!(bad["code"], "VALIDATION");
    }

    #[test]
    fn automation_commands_over_ipc() {
        let f = fixture();
        let settings = invoke(&f.webview, "get_automation_settings", json!({})).unwrap();
        assert_eq!(settings["preventDuplicates"], true);
        assert_eq!(settings["maxRetries"], 5);
        let status = invoke(&f.webview, "automation_status", json!({})).unwrap();
        assert_eq!(status["online"], true);

        let rule = invoke(
            &f.webview,
            "save_rule",
            json!({ "rule": { "id": "", "name": "PDFs", "enabled": true,
                "conditions": { "extensions": ["pdf"] },
                "actions": { "folder": "/Users/me/Documents", "skipIfExists": false } } }),
        )
        .unwrap();
        let id = rule["id"].as_str().unwrap().to_owned();
        assert_ne!(id, "");
        assert_eq!(
            invoke(&f.webview, "list_rules", json!({})).unwrap()[0]["name"],
            "PDFs"
        );
        let bad = invoke(
            &f.webview,
            "save_rule",
            json!({ "rule": { "id": "", "name": "Nothing", "enabled": true, "conditions": {}, "actions": {} } }),
        )
        .unwrap_err();
        assert_eq!(bad["code"], "VALIDATION");
        invoke(&f.webview, "delete_rule", json!({ "id": id })).unwrap();
        assert_eq!(
            invoke(&f.webview, "list_rules", json!({})).unwrap(),
            json!([])
        );

        let schedule = invoke(
            &f.webview,
            "save_schedule",
            json!({ "schedule": { "id": "", "name": "Nights", "enabled": true, "days": [4, 0, 4],
                "startMinute": 1380, "endMinute": 360, "limitBps": 100_000 } }),
        )
        .unwrap();
        assert_eq!(schedule["days"], json!([0, 4]));
        assert_eq!(
            invoke(&f.webview, "list_schedules", json!({}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );

        // Duplicates come back with a machine-readable reason.
        let url = json!({ "request": { "url": "https://example.com/dup.zip" } });
        invoke(&f.webview, "add_download", url.clone()).unwrap();
        let dup = invoke(&f.webview, "add_download", url).unwrap_err();
        assert_eq!(dup["code"], "DUPLICATE");
        assert_eq!(dup["duplicate"]["reason"], "inProgress");
    }

    #[test]
    fn slow_mode_round_trips_over_ipc() {
        let f = fixture();
        let slow = invoke(&f.webview, "get_slow_mode", json!({})).unwrap();
        assert_eq!(slow["enabled"], false);
        let on = json!({ "enabled": true, "limitBps": 500_000 });
        let saved = invoke(&f.webview, "set_slow_mode", json!({ "slowMode": on })).unwrap();
        assert_eq!(saved, on);
        assert_eq!(invoke(&f.webview, "get_slow_mode", json!({})).unwrap(), on);
        let bad = json!({ "enabled": true, "limitBps": 1 });
        let err = invoke(&f.webview, "set_slow_mode", json!({ "slowMode": bad })).unwrap_err();
        assert_eq!(err["code"], "VALIDATION");
    }

    #[test]
    fn a_download_without_a_page_has_none_to_open() {
        let f = fixture();
        let task = invoke(
            &f.webview,
            "add_download",
            json!({ "request": { "url": "https://example.com/a.zip" } }),
        )
        .unwrap();
        assert_eq!(task.get("pageUrl"), None);
        let err = invoke(&f.webview, "open_source_page", json!({ "id": task["id"] })).unwrap_err();
        assert_eq!(err["code"], "NOT_FOUND");
    }

    #[test]
    fn engine_settings_round_trip_over_ipc() {
        let f = fixture();
        let mut settings = invoke(&f.webview, "get_engine_settings", json!({})).unwrap();
        settings["maxConcurrentDownloads"] = json!(7);
        let saved = invoke(
            &f.webview,
            "update_engine_settings",
            json!({ "settings": settings }),
        )
        .unwrap();
        assert_eq!(saved["maxConcurrentDownloads"], 7);

        settings["maxConcurrentDownloads"] = json!(0);
        let err = invoke(
            &f.webview,
            "update_engine_settings",
            json!({ "settings": settings }),
        )
        .unwrap_err();
        assert_eq!(err["code"], "VALIDATION");
    }
}

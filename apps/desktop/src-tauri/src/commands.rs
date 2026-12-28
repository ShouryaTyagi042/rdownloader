//! Tauri commands. Each one is a thin adapter over `rdownloader-core`.
//!
//! Commands are generic over the Tauri runtime so tests can drive them
//! through Tauri's mock runtime with real IPC requests.

use rdownloader_core::ipc::{AppInfo, IpcError};
use tauri::{AppHandle, Runtime, State};

use crate::state::AppState;

#[tauri::command]
pub async fn app_info<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> Result<AppInfo, IpcError> {
    let package = app.package_info();
    Ok(AppInfo {
        name: package.name.clone(),
        version: package.version.to_string(),
        database_path: state.db.path().display().to_string(),
        schema_version: state.db.schema_version().await?,
    })
}

#[cfg(test)]
mod tests {
    use rdownloader_core::Database;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;

    use super::*;

    #[test]
    fn app_info_round_trips_over_ipc() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let db = tauri::async_runtime::block_on(Database::open(&db_path)).unwrap();

        let app = mock_builder()
            .manage(AppState { db })
            .invoke_handler(tauri::generate_handler![app_info])
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();

        let response = get_ipc_response(
            &webview,
            InvokeRequest {
                cmd: "app_info".into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: InvokeBody::default(),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .expect("app_info should succeed");

        let info: serde_json::Value = response.deserialize().unwrap();
        assert_eq!(info["schemaVersion"], 1);
        assert_eq!(info["databasePath"], db_path.display().to_string());
        assert!(info["version"].is_string());
    }
}

//! Maps protocol commands onto download manager operations.

use rdownloader_core::download::{AddDownloadRequest, DownloadId, DownloadOrigin, HttpHeader};
use rdownloader_core::ipc::IpcError;
use rdownloader_core::{DownloadManager, ManagerEvent};
use rdownloader_protocol::{CaptureMedia, Command, ErrorBody, Reply, error_codes};
use serde_json::{Value, json};

/// Most downloads returned by `listDownloads` (keeps replies well under
/// Chrome's 1 MB message limit).
pub const LIST_LIMIT: usize = 50;

/// Called when the extension asks to open a page in Media Capture.
pub type CaptureHook = std::sync::Arc<dyn Fn(CaptureMedia) + Send + Sync>;

/// Runs one command. `Subscribe` is handled by the connection, not here.
pub async fn dispatch(
    manager: &DownloadManager,
    app_version: &str,
    on_capture: Option<&CaptureHook>,
    command: Command,
) -> Result<Value, ErrorBody> {
    match command {
        Command::CaptureMedia(capture) => match on_capture {
            Some(hook) => {
                hook(capture);
                Ok(json!({ "opened": true }))
            }
            None => Err(ErrorBody {
                code: "NOT_SUPPORTED".into(),
                message: "This RDownloader build can't open Media Capture.".into(),
            }),
        },
        Command::Ping => Ok(json!({ "appVersion": app_version, "engine": manager.health() })),
        Command::AddDownload(add) => {
            let destination_dir = match add.subfolder.as_deref() {
                Some(name) => Some(
                    manager
                        .default_subfolder(name)
                        .await
                        .map_err(|e| body(e.into()))?
                        .display()
                        .to_string(),
                ),
                None => None,
            };
            let request = AddDownloadRequest {
                destination_dir,
                url: add.url,
                filename: add.filename,
                headers: add.referrer.map(|r| {
                    vec![HttpHeader {
                        name: "Referer".into(),
                        value: r,
                    }]
                }),
                start_paused: add.start_paused,
                origin: Some(DownloadOrigin::Extension),
                page_url: add.page_url,
                ..AddDownloadRequest::default()
            };
            to_value(manager.add(request).await)
        }
        Command::ListDownloads => manager
            .list()
            .await
            .map(|mut tasks| {
                tasks.truncate(LIST_LIMIT);
                json!(tasks)
            })
            .map_err(|e| body(e.into())),
        Command::Pause { download_id } => to_value(manager.pause(parse_id(&download_id)?).await),
        Command::Resume { download_id } => to_value(manager.resume(parse_id(&download_id)?).await),
        Command::Cancel { download_id } => to_value(manager.cancel(parse_id(&download_id)?).await),
        Command::Subscribe => Ok(json!({ "subscribed": true })),
    }
}

/// Converts a manager event into an extension event.
#[must_use]
pub fn event_reply(event: ManagerEvent) -> Reply {
    let (name, payload) = match event {
        ManagerEvent::Task(task) => ("task", json!(task)),
        ManagerEvent::Progress { updates, stats } => {
            ("progress", json!({ "updates": updates, "stats": stats }))
        }
        ManagerEvent::Removed(id) => ("removed", json!({ "id": id })),
        ManagerEvent::Engine(health) => ("engine", json!(health)),
        ManagerEvent::Automation(status) => ("automation", json!(status)),
    };
    Reply::Event {
        event: name.into(),
        payload,
    }
}

fn parse_id(id: &str) -> Result<DownloadId, ErrorBody> {
    id.parse().map_err(|_| ErrorBody {
        code: error_codes::INVALID_REQUEST.into(),
        message: "downloadId must be a UUID".into(),
    })
}

fn to_value<T: serde::Serialize>(result: rdownloader_core::Result<T>) -> Result<Value, ErrorBody> {
    match result {
        Ok(v) => Ok(json!(v)),
        Err(e) => Err(body(e.into())),
    }
}

fn body(e: IpcError) -> ErrorBody {
    let code = serde_json::to_value(e.code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "INTERNAL".into());
    ErrorBody {
        code,
        message: e.message,
    }
}

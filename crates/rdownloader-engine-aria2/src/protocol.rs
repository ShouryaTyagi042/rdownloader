//! aria2 response shapes and their mapping to engine-neutral types.
//! aria2 encodes every number as a decimal string.

use std::path::PathBuf;

use rdownloader_core::download::{DownloadError, GlobalStats};
use rdownloader_core::engine::{EngineRef, EngineSnapshot, EngineTaskEvent, EngineTaskState};
use serde::Deserialize;

/// Keys requested from `tellStatus` / `tellActive`.
pub const STATUS_KEYS: &[&str] = &[
    "gid",
    "status",
    "totalLength",
    "completedLength",
    "downloadSpeed",
    "connections",
    "errorCode",
    "errorMessage",
    "files",
];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusResponse {
    pub gid: String,
    pub status: String,
    #[serde(default)]
    pub total_length: Option<String>,
    #[serde(default)]
    pub completed_length: Option<String>,
    #[serde(default)]
    pub download_speed: Option<String>,
    #[serde(default)]
    pub connections: Option<String>,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
    #[serde(default)]
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Deserialize)]
pub struct FileEntry {
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalStatResponse {
    pub download_speed: String,
    pub num_active: String,
    pub num_waiting: String,
    pub num_stopped: String,
}

fn num(s: Option<&str>) -> u64 {
    s.and_then(|v| v.parse().ok()).unwrap_or(0)
}

impl StatusResponse {
    pub fn into_snapshot(self) -> EngineSnapshot {
        let state = match self.status.as_str() {
            "active" => EngineTaskState::Active,
            "paused" => EngineTaskState::Paused,
            "complete" => EngineTaskState::Complete,
            "error" => EngineTaskState::Error,
            "removed" => EngineTaskState::Removed,
            _ => EngineTaskState::Waiting,
        };
        let total = num(self.total_length.as_deref());
        let error = (state == EngineTaskState::Error).then(|| {
            let code = self.error_code.clone().unwrap_or_else(|| "1".into());
            DownloadError {
                message: self
                    .error_message
                    .clone()
                    .filter(|m| !m.is_empty())
                    .unwrap_or_else(|| describe_error(&code).to_owned()),
                code: format!("aria2:{code}"),
            }
        });
        EngineSnapshot {
            engine_ref: EngineRef(self.gid),
            state,
            // aria2 reports 0 until it knows the size.
            total_bytes: (total > 0 || state == EngineTaskState::Complete).then_some(total),
            downloaded_bytes: num(self.completed_length.as_deref()),
            speed_bps: num(self.download_speed.as_deref()),
            connections: u32::try_from(num(self.connections.as_deref())).unwrap_or(u32::MAX),
            file_path: self
                .files
                .into_iter()
                .next()
                .map(|f| f.path)
                .filter(|p| !p.is_empty())
                .map(PathBuf::from),
            error,
        }
    }
}

impl GlobalStatResponse {
    pub fn into_stats(self) -> GlobalStats {
        let count = |s: &str| u32::try_from(num(Some(s))).unwrap_or(u32::MAX);
        GlobalStats {
            download_speed_bps: num(Some(&self.download_speed)),
            active: count(&self.num_active),
            waiting: count(&self.num_waiting),
            stopped: count(&self.num_stopped),
        }
    }
}

/// Maps an aria2 notification method to a lifecycle event.
pub fn task_event(method: &str) -> Option<EngineTaskEvent> {
    Some(match method {
        "aria2.onDownloadStart" => EngineTaskEvent::Started,
        "aria2.onDownloadPause" => EngineTaskEvent::Paused,
        "aria2.onDownloadStop" => EngineTaskEvent::Stopped,
        "aria2.onDownloadComplete" | "aria2.onBtDownloadComplete" => EngineTaskEvent::Completed,
        "aria2.onDownloadError" => EngineTaskEvent::Failed,
        _ => return None,
    })
}

/// Human descriptions for aria2's exit/error codes (aria2c(1), "EXIT STATUS").
fn describe_error(code: &str) -> &'static str {
    match code {
        "2" => "The connection timed out.",
        "3" => "The file was not found on the server.",
        "6" => "A network problem occurred.",
        "9" => "There isn't enough disk space.",
        "13" => "A file with the same name already exists.",
        "15" | "16" => "The file couldn't be opened or created.",
        "19" => "The server name couldn't be resolved.",
        "22" => "The server's response was invalid.",
        "24" => "The server requires authorisation.",
        "32" => "The downloaded file didn't match its checksum.",
        _ => "The download failed.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status(v: serde_json::Value) -> EngineSnapshot {
        serde_json::from_value::<StatusResponse>(v)
            .unwrap()
            .into_snapshot()
    }

    #[test]
    fn parses_an_active_download() {
        let s = status(json!({
            "gid": "2089b05ecca3d829", "status": "active",
            "totalLength": "1000", "completedLength": "250",
            "downloadSpeed": "50", "connections": "4",
            "files": [{"path": "/tmp/a.zip"}]
        }));
        assert_eq!(s.state, EngineTaskState::Active);
        assert_eq!(s.total_bytes, Some(1000));
        assert_eq!(s.downloaded_bytes, 250);
        assert_eq!(s.connections, 4);
        assert_eq!(s.file_path, Some(PathBuf::from("/tmp/a.zip")));
        assert!(s.error.is_none());
    }

    #[test]
    fn unknown_size_and_path_are_none() {
        let s = status(json!({
            "gid": "1", "status": "waiting", "totalLength": "0", "files": [{"path": ""}]
        }));
        assert_eq!(s.state, EngineTaskState::Waiting);
        assert_eq!(s.total_bytes, None);
        assert_eq!(s.file_path, None);
    }

    #[test]
    fn errors_carry_code_and_message() {
        let s =
            status(json!({"gid": "1", "status": "error", "errorCode": "32", "errorMessage": ""}));
        let e = s.error.unwrap();
        assert_eq!(e.code, "aria2:32");
        assert!(e.message.contains("checksum"));
    }

    #[test]
    fn maps_notifications() {
        assert_eq!(
            task_event("aria2.onDownloadComplete"),
            Some(EngineTaskEvent::Completed)
        );
        assert_eq!(
            task_event("aria2.onDownloadError"),
            Some(EngineTaskEvent::Failed)
        );
        assert_eq!(task_event("aria2.somethingElse"), None);
    }
}

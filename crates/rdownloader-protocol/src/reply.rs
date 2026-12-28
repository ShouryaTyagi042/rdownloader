//! Messages from the app (and the host itself) back to the extension.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Reply {
    /// Successful answer to request `id`.
    Result { id: String, payload: Value },
    /// Failed request; `id` is `None` when the request couldn't be read.
    Error {
        id: Option<String>,
        error: ErrorBody,
    },
    /// Pushed without a request: `task`, `progress`, `removed`, `connection`.
    Event { event: String, payload: Value },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

impl Reply {
    #[must_use]
    pub fn error(id: Option<String>, code: &str, message: impl Into<String>) -> Self {
        Self::Error {
            id,
            error: ErrorBody {
                code: code.to_owned(),
                message: message.into(),
            },
        }
    }
}

/// Error codes added by the bridge and host (app errors reuse `IpcErrorCode`).
pub mod error_codes {
    pub const INVALID_REQUEST: &str = "INVALID_REQUEST";
    pub const APP_NOT_RUNNING: &str = "APP_NOT_RUNNING";
    pub const UNAUTHORIZED: &str = "UNAUTHORIZED";
    pub const VERSION_MISMATCH: &str = "VERSION_MISMATCH";
    pub const TOO_LARGE: &str = "TOO_LARGE";
}

/// First line the host sends on the socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hello {
    pub version: u32,
    pub token: String,
}

/// The app's answer to a valid `Hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    pub version: u32,
    pub app_version: String,
}

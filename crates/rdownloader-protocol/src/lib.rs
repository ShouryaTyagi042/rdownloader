//! Wire protocol shared by the native messaging host and the app's bridge.
//!
//! ```text
//! extension ──(Chrome stdio frames)──► rdownloader-host ──(NDJSON over a Unix socket)──► app
//! ```
//!
//! Requests are validated strictly here, in the host and again in the app:
//! a closed set of commands, no unknown fields, bounded sizes. Replies flow
//! back from the trusted app and are passed through.

pub mod framing;
pub mod paths;
pub mod reply;
pub mod request;

pub use reply::{ErrorBody, Reply, error_codes};
pub use request::{AddDownload, CaptureMedia, Command, Request, parse_request};

/// Bumped on incompatible changes; checked during the socket handshake.
pub const PROTOCOL_VERSION: u32 = 1;
/// Largest request accepted from the extension or forwarded to the app.
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Chrome rejects host → extension messages larger than 1 MB.
pub const MAX_TO_EXTENSION_BYTES: usize = 1024 * 1024;
/// Largest single line accepted on the socket (replies and events).
pub const MAX_SOCKET_LINE_BYTES: usize = 512 * 1024;

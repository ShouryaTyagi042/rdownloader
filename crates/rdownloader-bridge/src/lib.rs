//! The app side of the browser bridge.
//!
//! The native messaging host (started by Chrome) connects to a Unix socket
//! in a private folder, proves it runs as the same user (peer credentials)
//! and knows the per-launch token, then sends validated requests. Each
//! request maps onto one [`DownloadManager`] operation; events are streamed
//! back after `subscribe`.

mod dispatch;
#[cfg(unix)]
mod server;

pub use dispatch::{CaptureHook, dispatch};
#[cfg(unix)]
pub use server::{Bridge, BridgeConfig};

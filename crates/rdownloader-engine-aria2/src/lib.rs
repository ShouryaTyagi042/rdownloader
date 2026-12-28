//! aria2 download engine for RDownloader.
//!
//! - [`binary`] finds `aria2c`.
//! - [`config`] renders aria2's config file (loopback-only RPC, random secret).
//! - [`process`] launches aria2 and waits until its RPC answers.
//! - [`rpc`] is an async JSON-RPC client over aria2's WebSocket endpoint.
//! - [`engine`] supervises the process and implements
//!   [`rdownloader_core::engine::DownloadEngine`].

pub mod binary;
pub mod config;
pub mod engine;
pub mod process;
mod protocol;
pub mod rpc;

pub use engine::{Aria2Config, Aria2Engine};

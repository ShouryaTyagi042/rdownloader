//! Domain core for RDownloader.
//!
//! Everything here is independent of Tauri and of any concrete download
//! engine, so it can be unit-tested without a webview or external binaries.
//! The desktop crate wires these pieces into the application.

pub mod db;
pub mod error;
pub mod ipc;
pub mod settings;
pub mod task;

pub use db::Database;
pub use error::{CoreError, Result};
pub use settings::SettingsRepository;
pub use task::{InvalidTransition, TaskStatus};

//! Domain core for RDownloader.
//!
//! Everything here is independent of Tauri and of any concrete download
//! engine, so it can be unit-tested without a webview or external binaries.
//! The desktop crate wires these pieces into the application.

pub mod automation;
pub mod db;
pub mod download;
pub mod engine;
pub mod engine_settings;
pub mod error;
pub mod ipc;
pub mod library;
pub mod manager;
pub mod media;
pub mod playlist;
pub mod playlist_repo;
pub mod repository;
pub mod session;
pub mod settings;
pub mod task;
pub mod tools;
pub mod validation;

pub use db::Database;
pub use error::{CoreError, Result};
pub use manager::{DownloadManager, ManagerEvent};
pub use settings::SettingsRepository;
pub use task::{InvalidTransition, TaskStatus};

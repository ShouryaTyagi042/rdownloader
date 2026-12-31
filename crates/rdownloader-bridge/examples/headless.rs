//! Runs the RDownloader backend without a window: database, aria2, download
//! manager and the browser bridge. Used by the extension's end-to-end tests
//! and handy for development.
//!
//! ```sh
//! RDOWNLOADER_DATA_DIR=/tmp/rd-data cargo run -p rdownloader-bridge --example headless
//! ```
//! Prints `RDOWNLOADER_HEADLESS_READY` once the bridge accepts connections.

use std::path::PathBuf;
use std::sync::Arc;

use rdownloader_bridge::{Bridge, BridgeConfig};
use rdownloader_core::engine::EngineKind;
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_core::{Database, DownloadManager};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine};
use rdownloader_engine_ytdlp::{YtDlpConfig, YtDlpEngine};
use rdownloader_protocol::paths;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("RDOWNLOADER_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .init();
    let data =
        PathBuf::from(std::env::var_os("RDOWNLOADER_DATA_DIR").ok_or("set RDOWNLOADER_DATA_DIR")?);
    let downloads = data.join("downloads");
    std::fs::create_dir_all(&downloads)?;

    let db = Database::open(&data.join("rdownloader.db")).await?;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = Aria2Engine::start(
        Aria2Config {
            binary: None,
            run_dir: data.join("run"),
            download_dir: downloads.clone(),
        },
        EngineSettings::default(),
        tx,
    );
    let (ytx, yrx) = tokio::sync::mpsc::unbounded_channel();
    let ytdlp = Arc::new(YtDlpEngine::start(
        &YtDlpConfig::default(),
        EngineSettings::default(),
        ytx,
    ));
    let manager =
        DownloadManager::with_engines(db.clone(), vec![Arc::new(engine), ytdlp.clone()], downloads);
    manager.set_extractor(ytdlp);
    manager.start_with(vec![(EngineKind::Aria2, rx), (EngineKind::YtDlp, yrx)]);
    let bridge = Bridge::start(
        BridgeConfig {
            dir: paths::bridge_dir(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            // No window here: report capture requests on stdout instead.
            on_capture: Some(Arc::new(|capture: rdownloader_protocol::CaptureMedia| {
                println!("RDOWNLOADER_CAPTURE {}", capture.url);
            })),
        },
        manager.clone(),
    )?;
    println!(
        "RDOWNLOADER_HEADLESS_READY {}",
        bridge.socket_path().display()
    );

    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
    bridge.shutdown().await;
    manager.shutdown().await;
    db.close().await;
    Ok(())
}

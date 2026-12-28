//! End to end: `DownloadManager` + real SQLite + real aria2 + local HTTP server.

mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rdownloader_core::download::{AddDownloadRequest, DownloadId, DownloadState, DownloadTask};
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_core::{Database, DownloadManager, ManagerEvent};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine, binary};
use support::{payload, serve};
use tokio::sync::{broadcast, mpsc};

const TIMEOUT: Duration = Duration::from_secs(30);

struct App {
    manager: DownloadManager,
    events: broadcast::Receiver<ManagerEvent>,
}

async fn start_app(root: &std::path::Path) -> App {
    binary::locate(None).expect("aria2c is required for these tests: brew install aria2");
    let downloads = root.join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let db = Database::open(&root.join("app.db")).await.unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    let engine = Aria2Engine::start(
        Aria2Config {
            binary: None,
            run_dir: root.join("run"),
            download_dir: downloads.clone(),
        },
        EngineSettings::default(),
        tx,
    );
    let manager = DownloadManager::new(db, Arc::new(engine), downloads);
    let events = manager.subscribe();
    manager.start(rx);
    App { manager, events }
}

impl App {
    async fn wait_for(
        &mut self,
        id: DownloadId,
        pred: impl Fn(&DownloadTask) -> bool,
    ) -> DownloadTask {
        tokio::time::timeout(TIMEOUT, async {
            loop {
                match self.events.recv().await {
                    Ok(ManagerEvent::Task(task)) if task.id == id && pred(&task) => return *task,
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(e) => panic!("event channel closed: {e}"),
                }
            }
        })
        .await
        .expect("timed out waiting for download state")
    }

    async fn wait_for_progress(&mut self, id: DownloadId, at_least: u64) {
        tokio::time::timeout(TIMEOUT, async {
            loop {
                if let Ok(ManagerEvent::Progress { updates, .. }) = self.events.recv().await
                    && updates
                        .iter()
                        .any(|u| u.id == id && u.downloaded_bytes >= at_least)
                {
                    return;
                }
            }
        })
        .await
        .expect("no progress reported");
    }
}

fn request(url: String, name: &str) -> AddDownloadRequest {
    AddDownloadRequest {
        url,
        filename: Some(name.into()),
        connections: Some(1),
        ..AddDownloadRequest::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_goes_from_queued_to_completed() {
    let root = tempfile::tempdir().unwrap();
    let content = payload(768 * 1024);
    let server = serve(content.clone(), None).await;
    let mut app = start_app(root.path()).await;

    let task = app
        .manager
        .add(request(server.url("/file.bin"), "out.bin"))
        .await
        .unwrap();
    assert_eq!(task.state, DownloadState::Queued);

    let done = app
        .wait_for(task.id, |t| {
            matches!(t.state, DownloadState::Completed { .. })
        })
        .await;
    assert_eq!(done.downloaded_bytes, content.len() as u64);
    assert_eq!(done.total_bytes, Some(content.len() as u64));
    let path = PathBuf::from(done.file_path.unwrap());
    assert_eq!(std::fs::read(path).unwrap(), *content);
    app.manager.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn unfinished_downloads_resume_automatically_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let content = payload(3 * 1024 * 1024);
    let server = serve(content.clone(), Some(Duration::from_millis(15))).await;

    let mut first = start_app(root.path()).await;
    let task = first
        .manager
        .add(request(server.url("/file.bin"), "big.bin"))
        .await
        .unwrap();
    first
        .wait_for(task.id, |t| {
            matches!(t.state, DownloadState::Downloading { .. })
        })
        .await;
    first.wait_for_progress(task.id, 256 * 1024).await;
    first.manager.shutdown().await;
    drop(first);

    // "Restart the app": new manager and engine over the same database.
    let mut second = start_app(root.path()).await;
    let done = second
        .wait_for(task.id, |t| {
            matches!(t.state, DownloadState::Completed { .. })
        })
        .await;
    let bytes = std::fs::read(PathBuf::from(done.file_path.unwrap())).unwrap();
    assert_eq!(bytes, *content);
    assert!(
        server
            .ranges()
            .iter()
            .filter_map(|r| r.strip_prefix("bytes="))
            .filter_map(|r| r.split('-').next()?.parse::<u64>().ok())
            .any(|start| start > 0),
        "second run should resume, not restart: {:?}",
        server.ranges()
    );
    second.manager.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn paused_downloads_stay_paused_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let server = serve(payload(2 * 1024 * 1024), Some(Duration::from_millis(20))).await;

    let mut first = start_app(root.path()).await;
    let task = first
        .manager
        .add(request(server.url("/file.bin"), "p.bin"))
        .await
        .unwrap();
    first
        .wait_for(task.id, |t| {
            matches!(t.state, DownloadState::Downloading { .. })
        })
        .await;
    first.manager.pause(task.id).await.unwrap();
    first.manager.shutdown().await;
    drop(first);

    let mut second = start_app(root.path()).await;
    // Recovery republishes the task; it must still be paused by the user.
    let after = second.wait_for(task.id, |_| true).await;
    assert!(matches!(
        after.state,
        DownloadState::Paused { by_user: true, .. }
    ));

    second.manager.resume(task.id).await.unwrap();
    second
        .wait_for(task.id, |t| {
            matches!(t.state, DownloadState::Completed { .. })
        })
        .await;
    second.manager.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_download_can_be_retried() {
    let root = tempfile::tempdir().unwrap();
    let server = serve(payload(1024), None).await;
    let mut app = start_app(root.path()).await;
    app.manager
        .update_engine_settings(EngineSettings {
            max_tries: 1,
            ..EngineSettings::default()
        })
        .await
        .unwrap();

    let task = app
        .manager
        .add(request(server.url("/missing"), "x.bin"))
        .await
        .unwrap();
    let failed = app
        .wait_for(task.id, |t| matches!(t.state, DownloadState::Failed { .. }))
        .await;
    assert!(
        matches!(failed.state, DownloadState::Failed { ref error, .. } if error.code == "aria2:3")
    );

    let retried = app.manager.retry(task.id).await.unwrap();
    assert_eq!(retried.state, DownloadState::Queued);
    app.wait_for(task.id, |t| matches!(t.state, DownloadState::Failed { .. }))
        .await;
    app.manager.shutdown().await;
}

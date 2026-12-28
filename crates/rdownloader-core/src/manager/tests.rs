//! Manager behaviour against a recording engine. The real aria2 adapter is
//! covered by integration tests in `rdownloader-engine-aria2`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::recovery::{HELD_AT_STARTUP_NOTE, MISSING_HEADERS_NOTE};
use super::*;
use crate::download::{AddDownloadRequest, DownloadState, HttpHeader, QueuePosition};
use crate::engine::{
    EngineAddRequest, EngineRef, EngineSnapshot, EngineTaskEvent, EngineTaskState,
};

#[derive(Debug, Clone)]
enum Call {
    Add(Box<EngineAddRequest>),
    Pause(String),
    Resume(String),
    Cancel(String),
    Forget(String),
    Reposition(String, QueuePosition),
    ApplyLimit(u64),
}

#[derive(Default)]
struct RecordingEngine {
    /// Defaults to aria2 (the file engine).
    media_engine: bool,
    calls: Mutex<Vec<Call>>,
    next_add_error: Mutex<Option<EngineError>>,
    next_resume_error: Mutex<Option<EngineError>>,
    snapshots: Mutex<HashMap<String, EngineSnapshot>>,
    counter: AtomicU64,
}

impl RecordingEngine {
    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    fn adds(&self) -> Vec<EngineAddRequest> {
        self.calls()
            .into_iter()
            .filter_map(|c| match c {
                Call::Add(r) => Some(*r),
                _ => None,
            })
            .collect()
    }
    fn record(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
    fn set_snapshot(&self, engine_ref: &EngineRef, snapshot: EngineSnapshot) {
        self.snapshots
            .lock()
            .unwrap()
            .insert(engine_ref.0.clone(), snapshot);
    }
}

#[async_trait]
impl DownloadEngine for RecordingEngine {
    fn kind(&self) -> EngineKind {
        if self.media_engine {
            EngineKind::YtDlp
        } else {
            EngineKind::Aria2
        }
    }
    fn new_ref(&self) -> EngineRef {
        EngineRef(format!(
            "{:016x}",
            self.counter.fetch_add(1, Ordering::SeqCst) + 1
        ))
    }
    async fn add(&self, request: EngineAddRequest) -> Result<(), EngineError> {
        self.record(Call::Add(Box::new(request)));
        self.next_add_error
            .lock()
            .unwrap()
            .take()
            .map_or(Ok(()), Err)
    }
    async fn pause(&self, r: &EngineRef) -> Result<(), EngineError> {
        self.record(Call::Pause(r.0.clone()));
        Ok(())
    }
    async fn resume(&self, r: &EngineRef) -> Result<(), EngineError> {
        self.record(Call::Resume(r.0.clone()));
        self.next_resume_error
            .lock()
            .unwrap()
            .take()
            .map_or(Ok(()), Err)
    }
    async fn cancel(&self, r: &EngineRef) -> Result<(), EngineError> {
        self.record(Call::Cancel(r.0.clone()));
        Ok(())
    }
    async fn reposition(&self, r: &EngineRef, to: QueuePosition) -> Result<(), EngineError> {
        self.record(Call::Reposition(r.0.clone(), to));
        Ok(())
    }
    async fn forget(&self, r: &EngineRef) -> Result<(), EngineError> {
        self.record(Call::Forget(r.0.clone()));
        Ok(())
    }
    async fn status(&self, r: &EngineRef) -> Result<EngineSnapshot, EngineError> {
        self.snapshots
            .lock()
            .unwrap()
            .get(&r.0)
            .cloned()
            .ok_or_else(|| EngineError::NotFound(r.0.clone()))
    }
    async fn active(&self) -> Result<Vec<EngineSnapshot>, EngineError> {
        Ok(self
            .snapshots
            .lock()
            .unwrap()
            .values()
            .filter(|s| s.state == EngineTaskState::Active)
            .cloned()
            .collect())
    }
    async fn global_stats(&self) -> Result<GlobalStats, EngineError> {
        Ok(GlobalStats::default())
    }
    async fn apply_settings(&self, s: &EngineSettings) -> Result<(), EngineError> {
        self.record(Call::ApplyLimit(s.max_overall_download_limit_bps));
        Ok(())
    }
    fn health(&self) -> EngineHealth {
        EngineHealth::Running {
            version: "test".into(),
        }
    }
    async fn shutdown(&self) {}
}

struct Harness {
    _dir: tempfile::TempDir,
    downloads: PathBuf,
    db: Database,
    engine: Arc<RecordingEngine>,
    manager: DownloadManager,
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let downloads = dir.path().join("downloads");
    std::fs::create_dir(&downloads).unwrap();
    let db = Database::open(&dir.path().join("t.db")).await.unwrap();
    let engine = Arc::new(RecordingEngine::default());
    let manager = DownloadManager::new(db.clone(), engine.clone(), downloads.clone());
    Harness {
        _dir: dir,
        downloads,
        db,
        engine,
        manager,
    }
}

fn req(url: &str) -> AddDownloadRequest {
    AddDownloadRequest {
        url: url.into(),
        ..AddDownloadRequest::default()
    }
}

fn snapshot(
    engine_ref: &EngineRef,
    state: EngineTaskState,
    done: u64,
    total: u64,
) -> EngineSnapshot {
    EngineSnapshot {
        engine_ref: engine_ref.clone(),
        state,
        total_bytes: Some(total),
        downloaded_bytes: done,
        speed_bps: 1000,
        connections: 4,
        file_path: None,
        error: None,
    }
}

impl Harness {
    async fn record(&self, id: DownloadId) -> DownloadRecord {
        DownloadRepository::new(self.db.clone())
            .get(id)
            .await
            .unwrap()
    }
    async fn engine_ref(&self, id: DownloadId) -> EngineRef {
        self.record(id).await.engine_ref.unwrap()
    }
    async fn event(&self, id: DownloadId, event: EngineTaskEvent) {
        let engine_ref = self.engine_ref(id).await;
        self.manager
            .handle_engine_event(EngineEvent::Task { engine_ref, event })
            .await;
    }
}

#[tokio::test]
async fn add_persists_then_submits_with_the_same_engine_ref() {
    let h = harness().await;
    let mut events = h.manager.subscribe();

    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();

    assert_eq!(task.state, DownloadState::Queued);
    assert_eq!(task.destination_dir, h.downloads.display().to_string());
    let adds = h.engine.adds();
    assert_eq!(adds.len(), 1);
    assert_eq!(adds[0].engine_ref, h.engine_ref(task.id).await);
    assert!(!adds[0].start_paused);
    assert!(matches!(events.try_recv(), Ok(ManagerEvent::Task(t)) if t.id == task.id));
}

#[tokio::test]
async fn invalid_requests_store_nothing() {
    let h = harness().await;
    let err = h.manager.add(req("file:///etc/passwd")).await.unwrap_err();
    assert!(matches!(err, CoreError::Validation(_)));
    assert_eq!(h.manager.list().await.unwrap(), Vec::new());
    assert_eq!(h.engine.calls().len(), 0);
}

#[tokio::test]
async fn credentials_reach_the_engine_but_never_the_database() {
    let h = harness().await;
    let mut request = req("https://example.com/private.zip");
    request.headers = Some(vec![
        HttpHeader {
            name: "Cookie".into(),
            value: "session=secret".into(),
        },
        HttpHeader {
            name: "Referer".into(),
            value: "https://example.com/".into(),
        },
    ]);
    let task = h.manager.add(request).await.unwrap();

    let sent = &h.engine.adds()[0].headers;
    assert!(sent.iter().any(|x| x.name == "Cookie"));

    let record = h.record(task.id).await;
    assert!(record.had_sensitive_headers);
    assert_eq!(record.safe_headers.len(), 1);
    let raw: String = sqlx::query_scalar("SELECT safe_headers FROM download_sources")
        .fetch_one(h.db.pool())
        .await
        .unwrap();
    assert!(!raw.contains("secret"));
}

#[tokio::test]
async fn engine_events_drive_the_lifecycle() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    let engine_ref = h.engine_ref(task.id).await;

    h.event(task.id, EngineTaskEvent::Started).await;
    assert!(matches!(
        h.manager.get(task.id).await.unwrap().state,
        DownloadState::Downloading { .. }
    ));

    let mut done = snapshot(&engine_ref, EngineTaskState::Complete, 500, 500);
    done.file_path = Some(h.downloads.join("a.zip"));
    h.engine.set_snapshot(&engine_ref, done);
    h.event(task.id, EngineTaskEvent::Completed).await;

    let finished = h.manager.get(task.id).await.unwrap();
    assert!(matches!(finished.state, DownloadState::Completed { .. }));
    assert_eq!(finished.downloaded_bytes, 500);
    assert_eq!(finished.filename.as_deref(), Some("a.zip"));
}

#[tokio::test]
async fn tiny_downloads_can_complete_before_start_is_seen() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/tiny"))
        .await
        .unwrap();
    h.event(task.id, EngineTaskEvent::Completed).await;
    assert!(matches!(
        h.manager.get(task.id).await.unwrap().state,
        DownloadState::Completed { .. }
    ));
}

#[tokio::test]
async fn pause_and_resume_go_through_the_engine() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    h.event(task.id, EngineTaskEvent::Started).await;

    let paused = h.manager.pause(task.id).await.unwrap();
    assert_eq!(
        paused.state,
        DownloadState::Paused {
            by_user: true,
            note: None,
            hold: None,
            scheduled_at: None,
        }
    );

    let resumed = h.manager.resume(task.id).await.unwrap();
    assert_eq!(resumed.state, DownloadState::Queued);

    let engine_ref = h.engine_ref(task.id).await.0;
    let calls = h.engine.calls();
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, Call::Pause(r) if *r == engine_ref))
    );
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, Call::Resume(r) if *r == engine_ref))
    );
}

#[tokio::test]
async fn late_start_event_does_not_undo_a_pause() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    h.manager.pause(task.id).await.unwrap();

    h.event(task.id, EngineTaskEvent::Started).await;

    assert!(matches!(
        h.manager.get(task.id).await.unwrap().state,
        DownloadState::Paused { by_user: true, .. }
    ));
}

#[tokio::test]
async fn resume_re_adds_when_the_engine_lost_the_download() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    h.manager.pause(task.id).await.unwrap();
    *h.engine.next_resume_error.lock().unwrap() = Some(EngineError::NotFound("x".into()));

    h.manager.resume(task.id).await.unwrap();

    let adds = h.engine.adds();
    assert_eq!(adds.len(), 2);
    assert_eq!(adds[0].engine_ref, adds[1].engine_ref);
}

#[tokio::test]
async fn invalid_commands_are_rejected() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    assert!(matches!(
        h.manager.resume(task.id).await,
        Err(CoreError::InvalidTransition(_))
    ));
    assert!(matches!(
        h.manager.retry(task.id).await,
        Err(CoreError::InvalidTransition(_))
    ));
    assert!(matches!(
        h.manager.pause(DownloadId::new()).await,
        Err(CoreError::NotFound(_))
    ));
}

#[tokio::test]
async fn cancel_removes_partial_files_inside_the_destination() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/big.iso"))
        .await
        .unwrap();
    let engine_ref = h.engine_ref(task.id).await;
    let partial = h.downloads.join("big.iso");
    std::fs::write(&partial, b"partial").unwrap();
    std::fs::write(h.downloads.join("big.iso.aria2"), b"ctl").unwrap();
    let mut active = snapshot(&engine_ref, EngineTaskState::Active, 7, 100);
    active.file_path = Some(partial.clone());
    h.engine.set_snapshot(&engine_ref, active);
    h.event(task.id, EngineTaskEvent::Started).await;
    h.manager.sample_progress(true).await.unwrap();

    let cancelled = h.manager.cancel(task.id).await.unwrap();

    assert_eq!(cancelled.state, DownloadState::Cancelled);
    assert!(!partial.exists());
    assert!(!h.downloads.join("big.iso.aria2").exists());
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Cancel(r) if *r == engine_ref.0))
    );
}

#[tokio::test]
async fn failure_then_retry_reuses_the_engine_ref() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/missing"))
        .await
        .unwrap();
    let engine_ref = h.engine_ref(task.id).await;
    let mut failed = snapshot(&engine_ref, EngineTaskState::Error, 0, 0);
    failed.error = Some(DownloadError {
        code: "aria2:3".into(),
        message: "Resource not found".into(),
    });
    h.engine.set_snapshot(&engine_ref, failed);
    h.event(task.id, EngineTaskEvent::Started).await;
    h.event(task.id, EngineTaskEvent::Failed).await;

    let state = h.manager.get(task.id).await.unwrap().state;
    assert!(matches!(state, DownloadState::Failed { ref error, .. } if error.code == "aria2:3"));

    let retried = h.manager.retry(task.id).await.unwrap();
    assert_eq!(retried.state, DownloadState::Queued);
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Forget(r) if *r == engine_ref.0))
    );
    assert_eq!(h.engine.adds().last().unwrap().engine_ref, engine_ref);
}

#[tokio::test]
async fn engine_rejection_marks_the_download_failed() {
    let h = harness().await;
    *h.engine.next_add_error.lock().unwrap() = Some(EngineError::Rejected("bad option".into()));
    let task = h.manager.add(req("https://example.com/a")).await.unwrap();
    assert!(
        matches!(task.state, DownloadState::Failed { ref error, .. } if error.code == "engine-rejected")
    );
}

#[tokio::test]
async fn unavailable_engine_keeps_downloads_queued_until_ready() {
    let h = harness().await;
    *h.engine.next_add_error.lock().unwrap() = Some(EngineError::Unavailable("starting".into()));
    let task = h.manager.add(req("https://example.com/a")).await.unwrap();
    assert_eq!(task.state, DownloadState::Queued);

    h.manager.handle_engine_event(EngineEvent::Ready).await;

    let adds = h.engine.adds();
    assert_eq!(adds.len(), 2, "resubmitted once the engine was ready");
    assert!(!adds[1].start_paused);
}

#[tokio::test]
async fn recovery_resumes_active_downloads_and_keeps_paused_ones_paused() {
    let h = harness().await;
    let active = h
        .manager
        .add(req("https://example.com/active"))
        .await
        .unwrap();
    h.event(active.id, EngineTaskEvent::Started).await;
    let paused = h
        .manager
        .add(req("https://example.com/paused"))
        .await
        .unwrap();
    h.manager.pause(paused.id).await.unwrap();
    let done = h
        .manager
        .add(req("https://example.com/done"))
        .await
        .unwrap();
    h.event(done.id, EngineTaskEvent::Completed).await;

    // Simulate an app restart: a new manager over the same database.
    let engine = Arc::new(RecordingEngine::default());
    let manager = DownloadManager::new(h.db.clone(), engine.clone(), h.downloads.clone());
    manager.handle_engine_event(EngineEvent::Ready).await;

    let adds = engine.adds();
    assert_eq!(adds.len(), 2, "completed download is not resubmitted");
    let by_url: HashMap<_, _> = adds.iter().map(|a| (a.url.path().to_owned(), a)).collect();
    assert!(!by_url["/active"].start_paused);
    assert!(by_url["/paused"].start_paused);
    assert_eq!(by_url["/active"].engine_ref, h.engine_ref(active.id).await);

    assert_eq!(
        manager.get(active.id).await.unwrap().state,
        DownloadState::Queued
    );
    assert!(matches!(
        manager.get(paused.id).await.unwrap().state,
        DownloadState::Paused { by_user: true, .. }
    ));
}

#[tokio::test]
async fn recovery_pauses_downloads_whose_credentials_were_lost() {
    let h = harness().await;
    let mut request = req("https://example.com/private");
    request.headers = Some(vec![HttpHeader {
        name: "Authorization".into(),
        value: "Bearer x".into(),
    }]);
    let task = h.manager.add(request).await.unwrap();

    let engine = Arc::new(RecordingEngine::default());
    let manager = DownloadManager::new(h.db.clone(), engine.clone(), h.downloads.clone());
    manager.handle_engine_event(EngineEvent::Ready).await;

    assert!(engine.adds()[0].start_paused);
    assert_eq!(engine.adds()[0].headers, Vec::new());
    let state = manager.get(task.id).await.unwrap().state;
    assert_eq!(
        state,
        DownloadState::Paused {
            by_user: false,
            note: Some(MISSING_HEADERS_NOTE.into()),
            hold: None,
            scheduled_at: None,
        }
    );
}

#[tokio::test]
async fn progress_samples_overlay_live_numbers() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    let engine_ref = h.engine_ref(task.id).await;
    h.event(task.id, EngineTaskEvent::Started).await;
    h.engine.set_snapshot(
        &engine_ref,
        snapshot(&engine_ref, EngineTaskState::Active, 250, 1000),
    );
    let mut events = h.manager.subscribe();

    assert!(h.manager.sample_progress(false).await.unwrap());

    let live = h.manager.get(task.id).await.unwrap();
    assert_eq!(live.downloaded_bytes, 250);
    assert_eq!(
        live.state,
        DownloadState::Downloading {
            speed_bps: 1000,
            connections: 4
        }
    );
    assert!(
        matches!(events.try_recv(), Ok(ManagerEvent::Progress { updates, .. }) if updates.len() == 1)
    );
}

#[tokio::test]
async fn sampling_is_skipped_when_nothing_is_in_flight() {
    let h = harness().await;
    assert!(!h.manager.sample_progress(false).await.unwrap());
}

#[tokio::test]
async fn engine_settings_round_trip_and_validate() {
    let h = harness().await;
    assert_eq!(
        h.manager.engine_settings().await.unwrap(),
        EngineSettings::default()
    );

    let custom = EngineSettings {
        max_concurrent_downloads: 5,
        ..EngineSettings::default()
    };
    h.manager
        .update_engine_settings(custom.clone())
        .await
        .unwrap();
    assert_eq!(h.manager.engine_settings().await.unwrap(), custom);

    let bad = EngineSettings {
        max_concurrent_downloads: 0,
        ..EngineSettings::default()
    };
    assert!(matches!(
        h.manager.update_engine_settings(bad).await,
        Err(CoreError::Validation(_))
    ));
}

#[tokio::test]
async fn pause_all_and_resume_all_cover_every_waiting_download() {
    let h = harness().await;
    let a = h.manager.add(req("https://example.com/a")).await.unwrap();
    let b = h.manager.add(req("https://example.com/b")).await.unwrap();
    h.event(b.id, EngineTaskEvent::Started).await;
    let done = h
        .manager
        .add(req("https://example.com/done"))
        .await
        .unwrap();
    h.event(done.id, EngineTaskEvent::Completed).await;

    assert_eq!(h.manager.pause_all().await.unwrap(), 2);
    for id in [a.id, b.id] {
        assert!(matches!(
            h.manager.get(id).await.unwrap().state,
            DownloadState::Paused { by_user: true, .. }
        ));
    }
    assert!(matches!(
        h.manager.get(done.id).await.unwrap().state,
        DownloadState::Completed { .. }
    ));

    assert_eq!(h.manager.resume_all().await.unwrap(), 2);
    assert_eq!(
        h.manager.get(a.id).await.unwrap().state,
        DownloadState::Queued
    );
}

#[tokio::test]
async fn moving_in_the_queue_sets_priority_and_repositions_in_the_engine() {
    let h = harness().await;
    let a = h.manager.add(req("https://example.com/a")).await.unwrap();
    let b = h.manager.add(req("https://example.com/b")).await.unwrap();

    let moved = h
        .manager
        .move_in_queue(b.id, QueuePosition::Front)
        .await
        .unwrap();
    assert!(moved.priority > h.manager.get(a.id).await.unwrap().priority);

    let back = h
        .manager
        .move_in_queue(b.id, QueuePosition::Back)
        .await
        .unwrap();
    assert!(back.priority < h.manager.get(a.id).await.unwrap().priority);

    let engine_ref = h.engine_ref(b.id).await.0;
    let calls = h.engine.calls();
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, Call::Reposition(r, QueuePosition::Front) if *r == engine_ref))
    );
    assert!(
        calls
            .iter()
            .any(|c| matches!(c, Call::Reposition(r, QueuePosition::Back) if *r == engine_ref))
    );
}

#[tokio::test]
async fn only_waiting_downloads_can_be_moved() {
    let h = harness().await;
    let a = h.manager.add(req("https://example.com/a")).await.unwrap();
    h.event(a.id, EngineTaskEvent::Started).await;
    assert!(matches!(
        h.manager.move_in_queue(a.id, QueuePosition::Front).await,
        Err(CoreError::InvalidTransition(_))
    ));
}

#[tokio::test]
async fn adding_at_the_front_jumps_the_queue() {
    let h = harness().await;
    let first = h
        .manager
        .add(req("https://example.com/first"))
        .await
        .unwrap();
    let mut urgent = req("https://example.com/urgent");
    urgent.queue_position = Some(QueuePosition::Front);

    let task = h.manager.add(urgent).await.unwrap();

    assert!(task.priority > first.priority);
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Reposition(_, QueuePosition::Front)))
    );
}

#[tokio::test]
async fn remove_hides_finished_downloads_and_rejects_active_ones() {
    let h = harness().await;
    let active = h
        .manager
        .add(req("https://example.com/active"))
        .await
        .unwrap();
    let done = h
        .manager
        .add(req("https://example.com/done"))
        .await
        .unwrap();
    h.event(done.id, EngineTaskEvent::Completed).await;
    let mut events = h.manager.subscribe();

    h.manager.remove(done.id).await.unwrap();

    assert!(matches!(events.try_recv(), Ok(ManagerEvent::Removed(id)) if id == done.id));
    let ids: Vec<_> = h
        .manager
        .list()
        .await
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, [active.id]);
    assert!(matches!(
        h.manager.remove(active.id).await,
        Err(CoreError::Validation(_))
    ));
}

#[tokio::test]
async fn removing_a_failed_download_cleans_its_partial_file() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/broken.bin"))
        .await
        .unwrap();
    let engine_ref = h.engine_ref(task.id).await;
    let partial = h.downloads.join("broken.bin");
    std::fs::write(&partial, b"half").unwrap();
    let mut active = snapshot(&engine_ref, EngineTaskState::Active, 4, 100);
    active.file_path = Some(partial.clone());
    h.engine.set_snapshot(&engine_ref, active);
    h.event(task.id, EngineTaskEvent::Started).await;
    h.manager.sample_progress(true).await.unwrap();
    h.event(task.id, EngineTaskEvent::Failed).await;

    h.manager.remove(task.id).await.unwrap();

    assert!(!partial.exists());
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Forget(r) if *r == engine_ref.0))
    );
}

#[tokio::test]
async fn completed_file_requires_a_finished_download_whose_file_exists() {
    let h = harness().await;
    let task = h
        .manager
        .add(req("https://example.com/a.zip"))
        .await
        .unwrap();
    assert!(matches!(
        h.manager.completed_file(task.id).await,
        Err(CoreError::InvalidTransition(_))
    ));

    let engine_ref = h.engine_ref(task.id).await;
    let file = h.downloads.join("a.zip");
    let mut done = snapshot(&engine_ref, EngineTaskState::Complete, 3, 3);
    done.file_path = Some(file.clone());
    h.engine.set_snapshot(&engine_ref, done);
    h.event(task.id, EngineTaskEvent::Completed).await;

    assert!(matches!(
        h.manager.completed_file(task.id).await,
        Err(CoreError::FileMissing(_))
    ));
    std::fs::write(&file, b"zip").unwrap();
    assert_eq!(h.manager.completed_file(task.id).await.unwrap(), file);
}

#[tokio::test]
async fn startup_can_hold_downloads_paused_but_engine_restarts_still_resume() {
    let h = harness().await;
    let task = h.manager.add(req("https://example.com/a")).await.unwrap();
    h.event(task.id, EngineTaskEvent::Started).await;
    h.manager
        .update_engine_settings(EngineSettings {
            resume_on_startup: false,
            ..EngineSettings::default()
        })
        .await
        .unwrap();

    // App restart with resume-on-startup off.
    let engine = Arc::new(RecordingEngine::default());
    let manager = DownloadManager::new(h.db.clone(), engine.clone(), h.downloads.clone());
    manager.handle_engine_event(EngineEvent::Ready).await;
    assert_eq!(
        manager.get(task.id).await.unwrap().state,
        DownloadState::Paused {
            by_user: false,
            note: Some(HELD_AT_STARTUP_NOTE.into()),
            hold: None,
            scheduled_at: None,
        }
    );
    assert!(engine.adds()[0].start_paused);

    // The user resumes; later aria2 crashes and comes back mid-session.
    manager.resume(task.id).await.unwrap();
    manager.handle_engine_event(EngineEvent::Ready).await;
    assert_eq!(
        manager.get(task.id).await.unwrap().state,
        DownloadState::Queued
    );
    assert!(!engine.adds().last().unwrap().start_paused);
}

#[tokio::test]
async fn recovery_resubmits_in_queue_order() {
    let h = harness().await;
    let old = h.manager.add(req("https://example.com/old")).await.unwrap();
    let new = h.manager.add(req("https://example.com/new")).await.unwrap();
    let urgent = h
        .manager
        .add(req("https://example.com/urgent"))
        .await
        .unwrap();
    h.manager
        .move_in_queue(urgent.id, QueuePosition::Front)
        .await
        .unwrap();

    let engine = Arc::new(RecordingEngine::default());
    let manager = DownloadManager::new(h.db.clone(), engine.clone(), h.downloads.clone());
    manager.handle_engine_event(EngineEvent::Ready).await;

    let order: Vec<_> = engine
        .adds()
        .iter()
        .map(|a| a.url.path().to_owned())
        .collect();
    assert_eq!(order, ["/urgent", "/old", "/new"]);
    let _ = (old, new);
}

fn media_request(url: &str) -> AddDownloadRequest {
    AddDownloadRequest {
        url: url.into(),
        media: Some(crate::media::MediaSelection {
            format: "137+140".into(),
            audio_format: None,
            subtitles: vec!["en".into()],
        }),
        media_info: Some(crate::media::MediaInfo {
            title: Some("Conference talk".into()),
            duration: Some(1800.0),
            ..crate::media::MediaInfo::default()
        }),
        ..AddDownloadRequest::default()
    }
}

async fn two_engines() -> (Harness, Arc<RecordingEngine>, DownloadManager) {
    let h = harness().await;
    let media = Arc::new(RecordingEngine {
        media_engine: true,
        ..RecordingEngine::default()
    });
    let manager = DownloadManager::with_engines(
        h.db.clone(),
        vec![h.engine.clone(), media.clone()],
        h.downloads.clone(),
    );
    (h, media, manager)
}

#[tokio::test]
async fn media_downloads_go_to_the_media_engine() {
    let (h, media, manager) = two_engines().await;

    let task = manager
        .add(media_request("https://video.example/watch?v=1"))
        .await
        .unwrap();

    assert_eq!(task.kind, crate::download::DownloadKind::Media);
    assert_eq!(task.title.as_deref(), Some("Conference talk"));
    assert!(
        h.engine.adds().is_empty(),
        "file engine must not see media downloads"
    );
    let sent = media.adds();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].media.as_ref().unwrap().format, "137+140");
}

#[tokio::test]
async fn media_lifecycle_runs_through_extracting_and_processing() {
    let (_h, media, manager) = two_engines().await;
    let task = manager
        .add(media_request("https://video.example/watch?v=2"))
        .await
        .unwrap();
    let engine_ref = media.adds()[0].engine_ref.clone();
    let send = |event| EngineEvent::Task {
        engine_ref: engine_ref.clone(),
        event,
    };

    manager
        .handle_engine_event_from(EngineKind::YtDlp, send(EngineTaskEvent::Extracting))
        .await;
    assert_eq!(
        manager.get(task.id).await.unwrap().state,
        DownloadState::Extracting
    );
    manager
        .handle_engine_event_from(EngineKind::YtDlp, send(EngineTaskEvent::Started))
        .await;
    manager
        .handle_engine_event_from(EngineKind::YtDlp, send(EngineTaskEvent::Processing))
        .await;
    assert_eq!(
        manager.get(task.id).await.unwrap().state,
        DownloadState::Processing
    );
    manager
        .handle_engine_event_from(EngineKind::YtDlp, send(EngineTaskEvent::Completed))
        .await;
    assert!(matches!(
        manager.get(task.id).await.unwrap().state,
        DownloadState::Completed { .. }
    ));
}

#[tokio::test]
async fn events_from_one_engine_never_touch_the_other_engines_downloads() {
    let (h, media, manager) = two_engines().await;
    let file = manager.add(req("https://example.com/a.zip")).await.unwrap();
    let file_ref = h.engine.adds()[0].engine_ref.clone();
    let _ = media;
    // Same ref string reported by the *media* engine must be ignored.
    manager
        .handle_engine_event_from(
            EngineKind::YtDlp,
            EngineEvent::Task {
                engine_ref: file_ref,
                event: EngineTaskEvent::Started,
            },
        )
        .await;
    assert_eq!(
        manager.get(file.id).await.unwrap().state,
        DownloadState::Queued
    );
}

#[tokio::test]
async fn recovery_is_per_engine() {
    let (h, media, manager) = two_engines().await;
    manager.add(req("https://example.com/a.zip")).await.unwrap();
    manager
        .add(media_request("https://video.example/watch?v=3"))
        .await
        .unwrap();

    let files = Arc::new(RecordingEngine::default());
    let media2 = Arc::new(RecordingEngine {
        media_engine: true,
        ..RecordingEngine::default()
    });
    let restarted = DownloadManager::with_engines(
        h.db.clone(),
        vec![files.clone(), media2.clone()],
        h.downloads.clone(),
    );
    restarted
        .handle_engine_event_from(EngineKind::YtDlp, EngineEvent::Ready)
        .await;

    assert_eq!(
        media2.adds().len(),
        1,
        "media engine resubmits its own download"
    );
    assert!(files.adds().is_empty(), "file engine wasn't ready yet");
    assert_eq!(media2.adds()[0].media.as_ref().unwrap().subtitles, ["en"]);
    let _ = media;
}

#[tokio::test]
async fn invalid_media_selections_are_rejected() {
    let (_h, media, manager) = two_engines().await;
    let mut bad = media_request("https://video.example/watch?v=4");
    bad.media.as_mut().unwrap().format = "--exec=rm".into();
    assert!(matches!(
        manager.add(bad).await,
        Err(CoreError::Validation(_))
    ));
    assert!(media.adds().is_empty());
}

#[tokio::test]
async fn media_needs_a_media_engine_and_extraction_needs_an_extractor() {
    let h = harness().await;
    assert!(matches!(
        h.manager
            .add(media_request("https://video.example/watch?v=5"))
            .await,
        Err(CoreError::Engine(EngineError::Unavailable(_)))
    ));
    assert!(matches!(
        h.manager.extract("https://video.example/watch?v=5").await,
        Err(CoreError::Extraction(e)) if e.kind == crate::media::ExtractionErrorKind::ToolMissing
    ));
    assert!(matches!(
        h.manager.extract("ftp://x/y").await,
        Err(CoreError::Validation(_))
    ));
}

// ── playlists ────────────────────────────────────────────────────────────

struct PlaylistExtractor;

#[async_trait]
impl crate::media::MediaExtractor for PlaylistExtractor {
    async fn extract(
        &self,
        url: &url::Url,
    ) -> Result<crate::media::MediaExtractionResult, crate::media::ExtractionError> {
        let entries = (1..=4)
            .map(|i| crate::media::PlaylistEntry {
                id: format!("e{i}"),
                url: format!("https://video.example/watch?v={i}"),
                title: Some(format!("Episode {i}: Part/One")),
                duration: Some(60.0 * f64::from(i)),
                thumbnail: None,
            })
            .collect();
        Ok(crate::media::MediaExtractionResult {
            title: "Course".into(),
            thumbnail: None,
            duration: None,
            webpage_url: url.to_string(),
            extractor: "Example".into(),
            uploader: None,
            formats: vec![],
            subtitles: vec![],
            playlist: Some(crate::media::PlaylistInfo {
                title: "Rust Course".into(),
                count: 4,
                entries,
            }),
        })
    }
}

async fn playlist_harness() -> (
    Harness,
    Arc<RecordingEngine>,
    DownloadManager,
    crate::playlist::PlaylistView,
) {
    let (h, media, manager) = two_engines().await;
    manager.set_extractor(Arc::new(PlaylistExtractor));
    let view = manager
        .import_playlist("https://video.example/playlist?list=rust", false)
        .await
        .unwrap();
    (h, media, manager, view)
}

fn batch(id: &str) -> crate::playlist::PlaylistDownloadRequest {
    crate::playlist::PlaylistDownloadRequest {
        playlist_id: id.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn importing_stores_entries_in_order_and_is_idempotent() {
    let (_h, _media, manager, view) = playlist_harness().await;
    assert_eq!(view.title, "Rust Course");
    assert_eq!(
        view.items
            .iter()
            .map(|i| i.entry_id.as_str())
            .collect::<Vec<_>>(),
        ["e1", "e2", "e3", "e4"]
    );
    assert_eq!(view.items[2].duration, Some(180.0));

    let again = manager
        .import_playlist("https://video.example/playlist?list=rust", false)
        .await
        .unwrap();
    assert_eq!(again.id, view.id, "same URL refreshes the same playlist");
    assert_eq!(manager.playlists().await.unwrap().len(), 1);
}

#[tokio::test]
async fn non_playlists_are_rejected_on_import() {
    let (_h, _media, manager) = two_engines().await;
    manager.set_extractor(Arc::new(SingleVideoExtractor));
    assert!(matches!(
        manager
            .import_playlist("https://video.example/watch?v=1", false)
            .await,
        Err(CoreError::NotAPlaylist)
    ));
}

struct SingleVideoExtractor;

#[async_trait]
impl crate::media::MediaExtractor for SingleVideoExtractor {
    async fn extract(
        &self,
        url: &url::Url,
    ) -> Result<crate::media::MediaExtractionResult, crate::media::ExtractionError> {
        Ok(crate::media::MediaExtractionResult {
            title: "One".into(),
            thumbnail: None,
            duration: None,
            webpage_url: url.to_string(),
            extractor: "Example".into(),
            uploader: None,
            formats: vec![],
            subtitles: vec![],
            playlist: None,
        })
    }
}

#[tokio::test]
async fn downloads_selected_entries_with_rendered_names_and_profile() {
    let (h, media, manager, view) = playlist_harness().await;
    let mut request = batch(&view.id);
    request.entry_ids = Some(vec!["e2".into(), "e4".into()]);
    request.profile = Some(crate::playlist::QualityProfile::AudioMp3);

    let result = manager.download_playlist(request).await.unwrap();

    assert_eq!(
        result
            .queued
            .iter()
            .map(|q| q.entry_id.as_str())
            .collect::<Vec<_>>(),
        ["e2", "e4"]
    );
    let adds = media.adds();
    assert_eq!(
        adds[0].filename.as_deref(),
        Some("02 - Episode 2_ Part_One")
    );
    assert_eq!(
        adds[0].media.as_ref().unwrap().audio_format,
        Some(crate::media::AudioFormat::Mp3)
    );
    // Default: a subfolder named after the playlist.
    assert_eq!(adds[0].destination_dir, h.downloads.join("Rust Course"));
    assert!(h.downloads.join("Rust Course").is_dir());

    let stored = manager.playlist(&view.id).await.unwrap();
    let selected: Vec<_> = stored
        .items
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.entry_id.as_str())
        .collect();
    assert_eq!(selected, ["e2", "e4"]);
    assert_eq!(
        stored.items[1].download_id,
        Some(result.queued[0].download_id)
    );
    let task = manager.get(result.queued[0].download_id).await.unwrap();
    assert_eq!(task.origin, crate::download::DownloadOrigin::Playlist);
    assert_eq!(task.title.as_deref(), Some("Episode 2: Part/One"));
}

#[tokio::test]
async fn skips_entries_in_progress_or_already_downloaded() {
    let (h, media, manager, view) = playlist_harness().await;
    let first = manager.download_playlist(batch(&view.id)).await.unwrap();
    assert_eq!(first.queued.len(), 4);

    // e1 finished (file exists); e2..e4 still queued.
    let done = first.queued[0].download_id;
    let engine_ref = media.adds()[0].engine_ref.clone();
    let file = h.downloads.join("Rust Course").join("01.mp4");
    std::fs::write(&file, b"x").unwrap();
    let mut snap = snapshot(&engine_ref, EngineTaskState::Complete, 1, 1);
    snap.file_path = Some(file);
    media.set_snapshot(&engine_ref, snap);
    manager
        .handle_engine_event_from(
            EngineKind::YtDlp,
            EngineEvent::Task {
                engine_ref,
                event: EngineTaskEvent::Completed,
            },
        )
        .await;
    assert!(matches!(
        manager.get(done).await.unwrap().state,
        DownloadState::Completed { .. }
    ));

    let second = manager.download_playlist(batch(&view.id)).await.unwrap();
    assert_eq!(second.queued, Vec::new());
    let reasons: Vec<_> = second
        .skipped
        .iter()
        .map(|s| (s.entry_id.as_str(), s.reason))
        .collect();
    assert_eq!(
        reasons[0],
        ("e1", crate::playlist::SkipReason::AlreadyDownloaded)
    );
    assert!(
        reasons[1..]
            .iter()
            .all(|(_, r)| *r == crate::playlist::SkipReason::InProgress)
    );
    assert_eq!(media.adds().len(), 4, "nothing re-queued");

    // With skipping off, everything is queued again.
    let mut again = batch(&view.id);
    again.skip_existing = Some(false);
    assert_eq!(
        manager.download_playlist(again).await.unwrap().queued.len(),
        4
    );
}

#[tokio::test]
async fn skips_media_already_downloaded_through_another_link() {
    let (h, media, manager, view) = playlist_harness().await;
    let single = manager
        .add(media_request("https://video.example/watch?v=3"))
        .await
        .unwrap();
    let engine_ref = media.adds()[0].engine_ref.clone();
    let file = h.downloads.join("single.mp4");
    std::fs::write(&file, b"x").unwrap();
    let mut snap = snapshot(&engine_ref, EngineTaskState::Complete, 1, 1);
    snap.file_path = Some(file);
    media.set_snapshot(&engine_ref, snap);
    manager
        .handle_engine_event_from(
            EngineKind::YtDlp,
            EngineEvent::Task {
                engine_ref,
                event: EngineTaskEvent::Completed,
            },
        )
        .await;
    let _ = single;

    let result = manager.download_playlist(batch(&view.id)).await.unwrap();
    assert_eq!(result.queued.len(), 3);
    assert_eq!(
        result.skipped,
        [crate::playlist::SkippedEntry {
            entry_id: "e3".into(),
            reason: crate::playlist::SkipReason::Duplicate
        }]
    );
}

#[tokio::test]
async fn one_failing_entry_does_not_stop_the_batch() {
    let (_h, media, manager, view) = playlist_harness().await;
    // The second add attempt fails validation-free in the engine.
    *media.next_add_error.lock().unwrap() = None;
    let mut request = batch(&view.id);
    request.destination_dir = Some("/definitely/not/a/folder".into());
    request.subfolder = Some(false);
    let result = manager.download_playlist(request).await.unwrap();
    assert_eq!(result.failed.len(), 4, "every entry reports its own error");
    assert!(result.failed[0].message.contains("destination"));

    let ok = manager.download_playlist(batch(&view.id)).await.unwrap();
    assert_eq!(ok.queued.len(), 4);
}

#[tokio::test]
async fn invalid_templates_and_defaults_are_rejected() {
    let (_h, _media, manager, view) = playlist_harness().await;
    let mut request = batch(&view.id);
    request.name_template = Some("../{title}".into());
    assert!(matches!(
        manager.download_playlist(request).await,
        Err(CoreError::Validation(_))
    ));

    let defaults = crate::playlist::PlaylistDefaults {
        name_template: "{title} ({index})".into(),
        ..Default::default()
    };
    manager
        .update_playlist_defaults(defaults.clone())
        .await
        .unwrap();
    assert_eq!(manager.playlist_defaults().await.unwrap(), defaults);
    let bad = crate::playlist::PlaylistDefaults {
        name_template: "same".into(),
        ..Default::default()
    };
    assert!(manager.update_playlist_defaults(bad).await.is_err());
    assert!(matches!(
        manager.playlist("nope").await,
        Err(CoreError::PlaylistNotFound(_))
    ));
}

struct CountingExtractor(std::sync::atomic::AtomicUsize);

#[async_trait]
impl crate::media::MediaExtractor for CountingExtractor {
    async fn extract(
        &self,
        url: &url::Url,
    ) -> Result<crate::media::MediaExtractionResult, crate::media::ExtractionError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        PlaylistExtractor.extract(url).await
    }
}

#[tokio::test]
async fn importing_a_just_fetched_playlist_reuses_the_extraction() {
    let (_h, _media, manager) = two_engines().await;
    let counter = Arc::new(CountingExtractor(std::sync::atomic::AtomicUsize::new(0)));
    manager.set_extractor(counter.clone());
    let url = "https://video.example/playlist?list=rust";
    manager.extract(url).await.unwrap();
    manager.import_playlist(url, false).await.unwrap();
    assert_eq!(counter.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    manager.import_playlist(url, true).await.unwrap();
    assert_eq!(
        counter.0.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "refresh re-reads"
    );
}

#[path = "library_tests.rs"]
mod library_tests;

#[path = "automation_tests.rs"]
mod automation_tests;

//! Smart download management against the recording engine and a simulated
//! system (network and disk).

use std::sync::atomic::{AtomicBool, AtomicU64};

use chrono::{Duration as ChronoDuration, Utc};

use super::*;
use crate::automation::{
    AutomationSettings, BandwidthSchedule, DownloadRule, RuleActions, RuleConditions, RulePriority,
    SystemProbe,
};
use crate::download::{DuplicateReason, HoldReason, RetryPlan};
use crate::library::Category;

struct FakeSystem {
    online: AtomicBool,
    free: AtomicU64,
}

impl FakeSystem {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            online: AtomicBool::new(true),
            free: AtomicU64::new(u64::MAX / 2),
        })
    }
    fn set_online(&self, v: bool) {
        self.online.store(v, Ordering::SeqCst);
    }
    fn set_free(&self, v: u64) {
        self.free.store(v, Ordering::SeqCst);
    }
}

impl SystemProbe for FakeSystem {
    fn online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }
    fn free_space(&self, _: &std::path::Path) -> Option<u64> {
        Some(self.free.load(Ordering::SeqCst))
    }
}

async fn auto() -> (Harness, Arc<FakeSystem>) {
    let h = harness().await;
    let sys = FakeSystem::new();
    h.manager.set_system(sys.clone());
    (h, sys)
}

fn state(task: &DownloadTask) -> &DownloadState {
    &task.state
}

async fn get(h: &Harness, id: DownloadId) -> DownloadTask {
    h.manager.get(id).await.unwrap()
}

fn dup_reason(err: CoreError) -> DuplicateReason {
    match err {
        CoreError::Duplicate(d) => d.reason,
        other => panic!("expected a duplicate error, got {other:?}"),
    }
}

async fn complete_with_file(h: &Harness, id: DownloadId, name: &str) {
    let engine_ref = h.engine_ref(id).await;
    let file = h.downloads.join(name);
    std::fs::write(&file, b"done").unwrap();
    let mut done = snapshot(&engine_ref, EngineTaskState::Complete, 4, 4);
    done.file_path = Some(file);
    h.engine.set_snapshot(&engine_ref, done);
    h.event(id, EngineTaskEvent::Started).await;
    h.event(id, EngineTaskEvent::Completed).await;
}

async fn fail_with(h: &Harness, id: DownloadId, code: &str) {
    let engine_ref = h.engine_ref(id).await;
    let mut snap = snapshot(&engine_ref, EngineTaskState::Error, 0, 10);
    snap.error = Some(crate::download::DownloadError {
        code: code.into(),
        message: "boom".into(),
    });
    h.engine.set_snapshot(&engine_ref, snap);
    h.event(id, EngineTaskEvent::Failed).await;
}

#[tokio::test]
async fn duplicate_links_are_refused_unless_the_user_insists() {
    let (h, _) = auto().await;
    let first = h
        .manager
        .add(req("https://example.com/files/a.zip"))
        .await
        .unwrap();
    let err = h
        .manager
        .add(req("https://example.com/files/a.zip"))
        .await
        .unwrap_err();
    assert_eq!(dup_reason(err), DuplicateReason::InProgress);

    complete_with_file(&h, first.id, "a.zip").await;
    let err = h
        .manager
        .add(req("https://example.com/files/a.zip"))
        .await
        .unwrap_err();
    assert_eq!(dup_reason(err), DuplicateReason::AlreadyDownloaded);

    let again = h
        .manager
        .add(AddDownloadRequest {
            allow_duplicate: Some(true),
            ..req("https://example.com/files/a.zip")
        })
        .await
        .unwrap();
    assert_eq!(
        again.filename.as_deref(),
        Some("a (1).zip"),
        "never overwrites"
    );

    h.manager
        .update_automation_settings(AutomationSettings {
            prevent_duplicates: false,
            ..AutomationSettings::default()
        })
        .await
        .unwrap();
    assert!(
        h.manager
            .add(req("https://example.com/files/a.zip"))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn smart_names_come_from_the_link() {
    let (h, _) = auto().await;
    let t = h
        .manager
        .add(req(
            "https://example.com/r/Annual%20Report%202026.pdf?sig=x",
        ))
        .await
        .unwrap();
    assert_eq!(t.filename.as_deref(), Some("Annual Report 2026.pdf"));
    let t = h
        .manager
        .add(req("https://example.com/download.php?id=7"))
        .await
        .unwrap();
    assert_eq!(t.filename, None, "left to the server's Content-Disposition");
}

fn rule(name: &str, conditions: RuleConditions, actions: RuleActions) -> DownloadRule {
    DownloadRule {
        id: String::new(),
        name: name.into(),
        enabled: true,
        conditions,
        actions,
    }
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn rules_choose_folders_limits_priority_and_skip_existing_files() {
    let (h, _) = auto().await;
    let root = h.downloads.parent().unwrap().to_path_buf();
    let docs = root.join("Documents");
    let music = root.join("Music");
    let site = root.join("Example");
    let pdfs = h
        .manager
        .save_rule(rule(
            "PDFs → Documents",
            RuleConditions {
                extensions: vec!["pdf".into()],
                ..Default::default()
            },
            RuleActions {
                folder: Some(docs.display().to_string()),
                ..Default::default()
            },
        ))
        .await
        .unwrap();
    h.manager
        .save_rule(rule(
            "Audio → Music",
            RuleConditions {
                categories: vec![Category::Audio],
                ..Default::default()
            },
            RuleActions {
                folder: Some(music.display().to_string()),
                ..Default::default()
            },
        ))
        .await
        .unwrap();
    h.manager
        .save_rule(rule(
            "Example site",
            RuleConditions {
                domains: vec!["example.org".into()],
                ..Default::default()
            },
            RuleActions {
                folder: Some(site.display().to_string()),
                speed_limit_bps: Some(100_000),
                priority: Some(RulePriority::High),
                ..Default::default()
            },
        ))
        .await
        .unwrap();
    h.manager
        .save_rule(rule(
            "Skip existing",
            RuleConditions::default(),
            RuleActions {
                skip_if_exists: true,
                ..Default::default()
            },
        ))
        .await
        .unwrap();

    let pdf = h
        .manager
        .add(req("https://cdn.test/paper.pdf"))
        .await
        .unwrap();
    assert_eq!(pdf.destination_dir, docs.display().to_string());
    assert!(docs.is_dir(), "rule folders are created");
    assert_eq!(
        pdf.rule_name.as_deref(),
        Some("PDFs → Documents, Skip existing")
    );

    let song = h
        .manager
        .add(req("https://cdn.test/song.mp3"))
        .await
        .unwrap();
    assert_eq!(song.destination_dir, music.display().to_string());

    let from_site = h
        .manager
        .add(req("https://dl.example.org/tool.dmg"))
        .await
        .unwrap();
    assert_eq!(from_site.destination_dir, site.display().to_string());
    let add = h.engine.adds().into_iter().last().unwrap();
    assert_eq!(add.speed_limit_bps, Some(100_000));
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Reposition(_, QueuePosition::Front)))
    );

    // An explicit folder from the user wins over rules.
    let chosen = h
        .manager
        .add(AddDownloadRequest {
            destination_dir: Some(h.downloads.display().to_string()),
            ..req("https://cdn.test/other.pdf")
        })
        .await
        .unwrap();
    assert_eq!(chosen.destination_dir, h.downloads.display().to_string());

    // Skip-if-exists.
    std::fs::write(docs.join("exists.pdf"), b"x").unwrap();
    let err = h
        .manager
        .add(req("https://cdn.test/exists.pdf"))
        .await
        .unwrap_err();
    assert_eq!(dup_reason(err), DuplicateReason::FileExists);

    // Rules toggle independently.
    h.manager
        .save_rule(DownloadRule {
            enabled: false,
            ..pdfs
        })
        .await
        .unwrap();
    let second_pdf = h
        .manager
        .add(req("https://cdn.test/paper2.pdf"))
        .await
        .unwrap();
    assert_eq!(
        second_pdf.destination_dir,
        h.downloads.display().to_string()
    );
    assert_eq!(h.manager.rules().await.unwrap().len(), 4);
}

#[tokio::test]
async fn scheduled_downloads_wait_for_their_time() {
    let (h, _) = auto().await;
    let at = Utc::now() + ChronoDuration::hours(2);
    let t = h
        .manager
        .add(AddDownloadRequest {
            scheduled_at: Some(at),
            ..req("https://example.com/big.iso")
        })
        .await
        .unwrap();
    assert!(
        matches!(state(&t), DownloadState::Paused { by_user: false, hold: Some(HoldReason::Schedule), scheduled_at: Some(s), .. } if *s == at)
    );
    assert!(h.engine.adds()[0].start_paused);

    h.manager.automation_tick(Utc::now()).await.unwrap();
    assert!(matches!(
        get(&h, t.id).await.state,
        DownloadState::Paused { .. }
    ));
    assert_eq!(h.manager.automation_status().await.unwrap().scheduled, 1);
    h.manager
        .automation_tick(at + ChronoDuration::seconds(1))
        .await
        .unwrap();
    assert!(matches!(get(&h, t.id).await.state, DownloadState::Queued));
}

#[tokio::test]
async fn transient_failures_retry_with_backoff_until_the_budget_runs_out() {
    let (h, _) = auto().await;
    h.manager
        .update_automation_settings(AutomationSettings {
            max_retries: 2,
            retry_base_secs: 10,
            retry_max_secs: 100,
            ..AutomationSettings::default()
        })
        .await
        .unwrap();
    let t = h
        .manager
        .add(req("https://example.com/flaky.bin"))
        .await
        .unwrap();
    h.event(t.id, EngineTaskEvent::Started).await;
    fail_with(&h, t.id, "aria2:6").await;
    let DownloadState::Failed {
        retry:
            Some(RetryPlan {
                attempt,
                max_attempts,
                at,
            }),
        ..
    } = get(&h, t.id).await.state
    else {
        panic!("retry planned");
    };
    assert_eq!((attempt, max_attempts), (1, 2));
    let delay = (at - Utc::now()).num_seconds();
    assert!((6..=12).contains(&delay), "10 s ± 20%: {delay}");

    h.manager.automation_tick(Utc::now()).await.unwrap();
    assert!(
        matches!(get(&h, t.id).await.state, DownloadState::Failed { .. }),
        "not due yet"
    );
    h.manager
        .automation_tick(at + ChronoDuration::seconds(1))
        .await
        .unwrap();
    assert!(matches!(get(&h, t.id).await.state, DownloadState::Queued));

    // Second failure: attempt 2 (20 s); third: budget spent.
    h.event(t.id, EngineTaskEvent::Started).await;
    fail_with(&h, t.id, "aria2:2").await;
    let DownloadState::Failed {
        retry: Some(plan), ..
    } = get(&h, t.id).await.state
    else {
        panic!()
    };
    assert_eq!(plan.attempt, 2);
    h.manager
        .automation_tick(plan.at + ChronoDuration::seconds(1))
        .await
        .unwrap();
    h.event(t.id, EngineTaskEvent::Started).await;
    fail_with(&h, t.id, "aria2:2").await;
    assert!(matches!(
        get(&h, t.id).await.state,
        DownloadState::Failed { retry: None, .. }
    ));

    // A manual retry starts the budget over.
    h.manager.retry(t.id).await.unwrap();
    h.event(t.id, EngineTaskEvent::Started).await;
    fail_with(&h, t.id, "aria2:6").await;
    assert!(matches!(
        get(&h, t.id).await.state,
        DownloadState::Failed {
            retry: Some(RetryPlan { attempt: 1, .. }),
            ..
        }
    ));

    // Permanent errors aren't retried.
    let gone = h
        .manager
        .add(req("https://example.com/missing.bin"))
        .await
        .unwrap();
    h.event(gone.id, EngineTaskEvent::Started).await;
    fail_with(&h, gone.id, "aria2:3").await;
    assert!(matches!(
        get(&h, gone.id).await.state,
        DownloadState::Failed { retry: None, .. }
    ));
}

#[tokio::test]
async fn network_loss_holds_downloads_and_recovery_resumes_only_those() {
    let (h, sys) = auto().await;
    let a = h
        .manager
        .add(req("https://example.com/a.bin"))
        .await
        .unwrap();
    let b = h
        .manager
        .add(req("https://example.com/b.bin"))
        .await
        .unwrap();
    let mine = h
        .manager
        .add(req("https://example.com/c.bin"))
        .await
        .unwrap();
    h.manager.pause(mine.id).await.unwrap();
    h.event(a.id, EngineTaskEvent::Started).await;

    sys.set_online(false);
    h.manager.automation_tick(Utc::now()).await.unwrap();
    for id in [a.id, b.id] {
        assert!(matches!(
            get(&h, id).await.state,
            DownloadState::Paused {
                by_user: false,
                hold: Some(HoldReason::Offline),
                ..
            }
        ));
    }
    assert!(!h.manager.automation_status().await.unwrap().online);
    // New downloads wait too.
    let d = h
        .manager
        .add(req("https://example.com/d.bin"))
        .await
        .unwrap();
    assert!(matches!(
        d.state,
        DownloadState::Paused {
            hold: Some(HoldReason::Offline),
            ..
        }
    ));
    // The user pausing a held download makes it theirs.
    h.manager.pause(b.id).await.unwrap();

    sys.set_online(true);
    h.manager.automation_tick(Utc::now()).await.unwrap();
    assert!(matches!(get(&h, a.id).await.state, DownloadState::Queued));
    assert!(matches!(get(&h, d.id).await.state, DownloadState::Queued));
    assert!(matches!(
        get(&h, b.id).await.state,
        DownloadState::Paused {
            by_user: true,
            hold: None,
            ..
        }
    ));
    assert!(matches!(
        get(&h, mine.id).await.state,
        DownloadState::Paused { by_user: true, .. }
    ));
}

#[tokio::test]
async fn low_disk_space_holds_downloads_until_space_returns() {
    let (h, sys) = auto().await;
    let gib = 1024 * 1024 * 1024;
    let a = h
        .manager
        .add(req("https://example.com/a.bin"))
        .await
        .unwrap();
    sys.set_free(200 * 1024 * 1024);
    h.manager.automation_tick(Utc::now()).await.unwrap();
    assert!(matches!(
        get(&h, a.id).await.state,
        DownloadState::Paused {
            hold: Some(HoldReason::LowDisk),
            ..
        }
    ));
    let status = h.manager.automation_status().await.unwrap();
    assert_eq!(status.low_disk.len(), 1);
    assert_eq!(status.low_disk[0].free_bytes, 200 * 1024 * 1024);

    let b = h
        .manager
        .add(req("https://example.com/b.bin"))
        .await
        .unwrap();
    assert!(matches!(
        b.state,
        DownloadState::Paused {
            hold: Some(HoldReason::LowDisk),
            ..
        }
    ));

    sys.set_free(gib + 1); // above the threshold but within the headroom
    h.manager.automation_tick(Utc::now()).await.unwrap();
    assert!(
        matches!(get(&h, a.id).await.state, DownloadState::Paused { .. }),
        "no flapping"
    );
    sys.set_free(2 * gib);
    h.manager.automation_tick(Utc::now()).await.unwrap();
    assert!(matches!(get(&h, a.id).await.state, DownloadState::Queued));
    assert!(matches!(get(&h, b.id).await.state, DownloadState::Queued));
    assert_eq!(
        h.manager.automation_status().await.unwrap().low_disk,
        Vec::new()
    );
}

#[tokio::test]
async fn slow_mode_caps_the_speed_and_gives_the_users_limit_back() {
    use crate::engine_settings::{SlowMode, startup_settings};
    let (h, _) = auto().await;
    let last = |h: &Harness| match h.engine.calls().last() {
        Some(Call::ApplyLimit(n)) => *n,
        other => panic!("expected a limit, got {other:?}"),
    };
    let user = |bps| EngineSettings {
        max_overall_download_limit_bps: bps,
        ..EngineSettings::default()
    };
    h.manager
        .update_engine_settings(user(5_000_000))
        .await
        .unwrap();
    let on = SlowMode {
        enabled: true,
        limit_bps: 1_000_000,
    };
    assert_eq!(h.manager.set_slow_mode(on).await.unwrap(), on);
    assert_eq!(last(&h), 1_000_000);
    // Saving other settings keeps the cap, and so does a restart.
    h.manager.update_engine_settings(user(0)).await.unwrap();
    assert_eq!(last(&h), 1_000_000);
    let start = startup_settings(&h.manager.inner.settings).await.unwrap();
    assert_eq!(start.max_overall_download_limit_bps, 1_000_000);
    h.manager
        .update_engine_settings(user(5_000_000))
        .await
        .unwrap();

    let off = SlowMode {
        enabled: false,
        ..on
    };
    h.manager.set_slow_mode(off).await.unwrap();
    assert_eq!(last(&h), 5_000_000);
    assert_eq!(h.manager.slow_mode().await.unwrap(), off);
    let too_low = SlowMode { limit_bps: 1, ..on };
    assert!(h.manager.set_slow_mode(too_low).await.is_err());
}

#[tokio::test]
async fn downloads_remember_their_source_page() {
    let (h, _) = auto().await;
    let with_page = h
        .manager
        .add(AddDownloadRequest {
            page_url: Some("https://example.com/videos/1".into()),
            ..req("https://cdn.example.com/a.mp4")
        })
        .await
        .unwrap();
    fail_with(&h, with_page.id, "aria2:3").await;
    assert_eq!(
        get(&h, with_page.id).await.page_url.as_deref(),
        Some("https://example.com/videos/1")
    );
    let plain = h
        .manager
        .add(req("https://cdn.example.com/b.zip"))
        .await
        .unwrap();
    assert_eq!(plain.page_url, None);
}

#[tokio::test]
async fn bandwidth_schedules_cap_the_global_limit_while_active() {
    let (h, _) = auto().await;
    let all_day = BandwidthSchedule {
        id: String::new(),
        name: "Always".into(),
        enabled: true,
        days: (0..7).collect(),
        start_minute: 0,
        end_minute: 1439,
        limit_bps: 250_000,
    };
    // Covers every minute except 23:59; skip the edge.
    if chrono::Local::now().format("%H:%M").to_string() == "23:59" {
        return;
    }
    let saved = h.manager.save_schedule(all_day).await.unwrap();
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::ApplyLimit(250_000)))
    );
    let status = h.manager.automation_status().await.unwrap();
    assert_eq!(
        (status.schedule_limit_bps, status.active_schedule.as_deref()),
        (Some(250_000), Some("Always"))
    );

    // A tighter user limit stays; a looser one is capped.
    h.manager
        .update_engine_settings(EngineSettings {
            max_overall_download_limit_bps: 100_000,
            ..EngineSettings::default()
        })
        .await
        .unwrap();
    assert!(matches!(
        h.engine.calls().last(),
        Some(Call::ApplyLimit(100_000))
    ));
    h.manager
        .update_engine_settings(EngineSettings::default())
        .await
        .unwrap();
    assert!(matches!(
        h.engine.calls().last(),
        Some(Call::ApplyLimit(250_000))
    ));

    h.manager
        .save_schedule(BandwidthSchedule {
            enabled: false,
            ..saved
        })
        .await
        .unwrap();
    assert!(matches!(h.engine.calls().last(), Some(Call::ApplyLimit(0))));
    assert_eq!(
        h.manager
            .automation_status()
            .await
            .unwrap()
            .schedule_limit_bps,
        None
    );
}

#[tokio::test]
async fn single_downloads_jump_ahead_of_queued_playlist_items() {
    let (h, _) = auto().await;
    h.manager
        .add(AddDownloadRequest {
            origin: Some(crate::download::DownloadOrigin::Playlist),
            ..req("https://example.com/ep1.mp4")
        })
        .await
        .unwrap();
    assert!(
        !h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Reposition(..)))
    );
    h.manager
        .add(req("https://example.com/urgent.zip"))
        .await
        .unwrap();
    assert!(
        h.engine
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Reposition(_, QueuePosition::Front)))
    );
}

#[tokio::test]
async fn crash_recovery_is_reported() {
    let (h, _) = auto().await;
    h.manager.note_unclean_shutdown();
    let s = h.manager.automation_status().await.unwrap();
    assert!(s.recovered_after_crash);
}

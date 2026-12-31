//! Library processing against the manager harness and a fake prober.

use std::path::Path;
use std::time::Duration;

use super::*;
use crate::library::{
    Category, LibraryQuery, LibraryService, LibrarySettings, MediaProber, ProbeError, ProbeInfo,
    ProcessingStatus, VideoStream,
};

#[derive(Default)]
struct FakeProber {
    unavailable: bool,
    thumbs: Mutex<Vec<f64>>,
}

#[async_trait]
impl MediaProber for FakeProber {
    fn available(&self) -> bool {
        !self.unavailable
    }
    async fn probe(&self, path: &Path) -> Result<ProbeInfo, ProbeError> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match ext {
            "mp4" => Ok(ProbeInfo {
                container: Some("mov,mp4".into()),
                duration: Some(100.0),
                bitrate: Some(1_000_000),
                video: Some(VideoStream {
                    codec: Some("h264".into()),
                    width: Some(1280),
                    height: Some(720),
                }),
                audio_codec: Some("aac".into()),
                has_cover: false,
            }),
            "mp3" => Ok(ProbeInfo {
                container: Some("mp3".into()),
                duration: Some(1800.0),
                audio_codec: Some("mp3".into()),
                has_cover: true,
                ..ProbeInfo::default()
            }),
            _ => Err(ProbeError::Failed("Invalid data found".into())),
        }
    }
    async fn thumbnail(&self, _path: &Path, at: f64, out: &Path) -> Result<(), ProbeError> {
        self.thumbs.lock().unwrap().push(at);
        std::fs::write(out, b"jpeg").map_err(|e| ProbeError::Failed(e.to_string()))
    }
}

struct Lib {
    h: Harness,
    prober: Arc<FakeProber>,
    library: LibraryService,
}

async fn lib_with(prober: FakeProber) -> Lib {
    let h = harness().await;
    let prober = Arc::new(prober);
    let library = LibraryService::new(
        h.db.clone(),
        h.manager.clone(),
        prober.clone(),
        h.downloads.parent().unwrap().join("thumbs"),
    );
    Lib { h, prober, library }
}

/// Adds a download and completes it with a file holding `bytes`.
async fn finish(h: &Harness, url: &str, name: &str, bytes: &[u8]) -> DownloadId {
    let task = h.manager.add(req(url)).await.unwrap();
    let engine_ref = h.engine_ref(task.id).await;
    let file = h.downloads.join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, bytes).unwrap();
    let n = bytes.len() as u64;
    let mut done = snapshot(&engine_ref, EngineTaskState::Complete, n, n);
    done.file_path = Some(file);
    h.engine.set_snapshot(&engine_ref, done);
    h.event(task.id, EngineTaskEvent::Started).await;
    h.event(task.id, EngineTaskEvent::Completed).await;
    let state = h.manager.get(task.id).await.unwrap().state;
    assert!(
        matches!(state, DownloadState::Completed { .. }),
        "{name}: {state:?}"
    );
    task.id
}

/// Waits until nothing is pending and `ids` are all processed.
async fn settle(lib: &LibraryService, ids: &[DownloadId]) {
    for _ in 0..200 {
        let page = lib.list(&LibraryQuery::default()).await.unwrap();
        let done = ids.iter().all(|id| {
            page.items
                .iter()
                .any(|i| i.id == *id && i.status != ProcessingStatus::Pending)
        });
        if done && page.pending == 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let page = lib.list(&LibraryQuery::default()).await.unwrap();
    panic!(
        "library didn't settle: pending={} items={:?}",
        page.pending,
        page.items
            .iter()
            .map(|i| (i.filename.clone(), i.status, i.error.clone()))
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn completed_downloads_are_probed_categorised_thumbnailed_and_searchable() {
    let l = lib_with(FakeProber::default()).await;
    l.library.start();
    let movie = finish(
        &l.h,
        "https://example.com/v/Big_Buck_Bunny.mp4",
        "Big_Buck_Bunny.mp4",
        b"video",
    )
    .await;
    let talk = finish(
        &l.h,
        "https://example.com/a/show.mp3",
        "The Rust Podcast Episode 3.mp3",
        b"audio",
    )
    .await;
    let doc = finish(
        &l.h,
        "https://example.com/d/notes.pdf",
        "notes.pdf",
        b"%PDF",
    )
    .await;
    let zip = finish(&l.h, "https://example.com/z/data.zip", "data.zip", b"PK").await;
    settle(&l.library, &[movie, talk, doc, zip]).await;

    let v = l.library.item(movie).await.unwrap();
    assert_eq!(v.category, Category::Video);
    assert_eq!(
        (v.width, v.height, v.duration),
        (Some(1280), Some(720), Some(100.0))
    );
    assert_eq!(v.vcodec.as_deref(), Some("h264"));
    assert_eq!(v.size_bytes, Some(5));
    assert!(v.has_thumbnail);
    assert!(l.library.thumbnail_path(movie).exists());
    assert_eq!(
        l.library.item(talk).await.unwrap().category,
        Category::Podcast
    );
    assert_eq!(
        l.library.item(doc).await.unwrap().category,
        Category::Document
    );
    let z = l.library.item(zip).await.unwrap();
    assert_eq!(
        (z.category, z.status, z.has_thumbnail),
        (Category::Other, ProcessingStatus::Ready, false)
    );
    // Video frame at 10% of 100 s; cover art at 0 s.
    let mut ats = l.prober.thumbs.lock().unwrap().clone();
    ats.sort_by(f64::total_cmp);
    assert_eq!(ats, vec![0.0, 10.0]);

    let search = |s: &str| LibraryQuery {
        search: Some(s.into()),
        ..LibraryQuery::default()
    };
    let page = l.library.list(&search("buck bun")).await.unwrap();
    assert_eq!(
        page.items.iter().map(|i| i.id).collect::<Vec<_>>(),
        vec![movie]
    );
    assert_eq!(page.counts.all, 1);
    assert_eq!(
        l.library.list(&search("podcast")).await.unwrap().items[0].id,
        talk
    );
    assert_eq!(l.library.list(&search("zzz")).await.unwrap().total, 0);

    let all = l.library.list(&LibraryQuery::default()).await.unwrap();
    assert_eq!(
        (
            all.counts.all,
            all.counts.video,
            all.counts.podcast,
            all.counts.document,
            all.counts.other
        ),
        (4, 1, 1, 1, 1)
    );
    assert!(all.tools_available);
    assert_eq!(all.recent.len(), 4);
    let audio_only = LibraryQuery {
        category: Some(Category::Podcast),
        ..LibraryQuery::default()
    };
    assert_eq!(l.library.list(&audio_only).await.unwrap().total, 1);
    l.library.shutdown().await;
}

#[tokio::test]
async fn downloads_finished_earlier_are_added_on_start() {
    let l = lib_with(FakeProber::default()).await;
    let old = finish(&l.h, "https://example.com/old.mp4", "old.mp4", b"x").await;
    l.library.start();
    settle(&l.library, &[old]).await;
    assert_eq!(l.library.item(old).await.unwrap().category, Category::Video);
    l.library.shutdown().await;
}

#[tokio::test]
async fn identical_files_are_flagged_as_duplicates() {
    let l = lib_with(FakeProber::default()).await;
    l.library.start();
    let a = finish(&l.h, "https://a.example/x.zip", "x.zip", b"same bytes").await;
    let b = finish(&l.h, "https://b.example/y.zip", "y.zip", b"same bytes").await;
    let c = finish(&l.h, "https://c.example/z.zip", "z.zip", b"diff bytes").await;
    settle(&l.library, &[a, b, c]).await;
    assert_eq!(l.library.item(a).await.unwrap().duplicate_count, 1);
    assert_eq!(l.library.item(b).await.unwrap().duplicate_count, 1);
    assert_eq!(l.library.item(c).await.unwrap().duplicate_count, 0);
    let dups = l
        .library
        .list(&LibraryQuery {
            duplicates_only: Some(true),
            ..LibraryQuery::default()
        })
        .await
        .unwrap();
    let mut ids: Vec<_> = dups.items.iter().map(|i| i.id).collect();
    ids.sort();
    let mut want = vec![a, b];
    want.sort();
    assert_eq!(ids, want);
    assert_eq!(dups.counts.duplicates, 2);
    l.library.shutdown().await;
}

#[tokio::test]
async fn new_completions_move_into_their_category_folder() {
    let l = lib_with(FakeProber::default()).await;
    let earlier = finish(&l.h, "https://example.com/e.mp4", "earlier.mp4", b"e").await;
    let videos = l.h.downloads.parent().unwrap().join("Videos");
    l.library
        .update_settings(LibrarySettings {
            organize_by_category: true,
            folders: [(Category::Video, videos.display().to_string())].into(),
        })
        .await
        .unwrap();
    l.library.start();
    let fresh = finish(&l.h, "https://example.com/f.mp4", "fresh.mp4", b"f").await;
    let pdf = finish(&l.h, "https://example.com/f.pdf", "f.pdf", b"%PDF").await;
    settle(&l.library, &[earlier, fresh, pdf]).await;

    let moved = l.h.manager.get(fresh).await.unwrap();
    assert_eq!(
        moved.file_path.as_deref(),
        Some(videos.join("fresh.mp4").to_str().unwrap())
    );
    assert!(videos.join("fresh.mp4").exists());
    assert_eq!(l.library.item(fresh).await.unwrap().filename, "fresh.mp4");
    // No folder for documents, and earlier downloads aren't moved.
    assert!(l.h.downloads.join("f.pdf").exists());
    assert!(l.h.downloads.join("earlier.mp4").exists());
    l.library.shutdown().await;
}

#[tokio::test]
async fn organising_keeps_the_subfolder_a_download_was_saved_in() {
    let l = lib_with(FakeProber::default()).await;
    l.library.start();
    // The category folder may itself be inside the download folder.
    for (folder, name) in [
        (l.h.downloads.parent().unwrap().join("Videos"), "a.mp4"),
        (l.h.downloads.join("Videos"), "b.mp4"),
    ] {
        l.library
            .update_settings(LibrarySettings {
                organize_by_category: true,
                folders: [(Category::Video, folder.display().to_string())].into(),
            })
            .await
            .unwrap();
        let batch = format!("Lectures/{name}");
        let url = format!("https://example.com/{name}");
        let id = finish(&l.h, &url, &batch, name.as_bytes()).await;
        settle(&l.library, &[id]).await;
        let want = folder.join(&batch);
        assert!(want.exists(), "{}", want.display());
        let task = l.h.manager.get(id).await.unwrap();
        assert_eq!(task.file_path.as_deref(), want.to_str());

        // A file already inside the category folder stays where it is.
        if let Ok(inside) = want.strip_prefix(&l.h.downloads) {
            let placed = inside.with_file_name("c.mp4");
            let id = finish(
                &l.h,
                "https://example.com/c.mp4",
                placed.to_str().unwrap(),
                b"c",
            )
            .await;
            settle(&l.library, &[id]).await;
            assert!(l.h.downloads.join(&placed).exists());
        }
    }
    l.library.shutdown().await;
}

#[tokio::test]
async fn missing_files_are_detected_and_categories_can_be_overridden() {
    let l = lib_with(FakeProber::default()).await;
    l.library.start();
    let id = finish(&l.h, "https://example.com/m.mp4", "m.mp4", b"m").await;
    settle(&l.library, &[id]).await;

    let item = l
        .library
        .set_category(id, Some(Category::Course))
        .await
        .unwrap();
    assert_eq!(
        (item.category, item.category_overridden),
        (Category::Course, true)
    );
    let courses = LibraryQuery {
        category: Some(Category::Course),
        ..LibraryQuery::default()
    };
    assert_eq!(l.library.list(&courses).await.unwrap().total, 1);
    let item = l.library.set_category(id, None).await.unwrap();
    assert_eq!(
        (item.category, item.category_overridden),
        (Category::Video, false)
    );

    std::fs::remove_file(l.h.downloads.join("m.mp4")).unwrap();
    let page = l.library.list(&LibraryQuery::default()).await.unwrap();
    assert!(page.items[0].missing);
    assert_eq!(l.library.rescan().await.unwrap(), 1);
    l.library.shutdown().await;
}

#[tokio::test]
async fn without_ffmpeg_categories_come_from_the_extension() {
    let l = lib_with(FakeProber {
        unavailable: true,
        ..FakeProber::default()
    })
    .await;
    l.library.start();
    let id = finish(&l.h, "https://example.com/v.mp4", "v.mp4", b"v").await;
    settle(&l.library, &[id]).await;
    let item = l.library.item(id).await.unwrap();
    assert_eq!(
        (item.category, item.has_thumbnail, item.width),
        (Category::Video, false, None)
    );
    assert!(
        !l.library
            .list(&LibraryQuery::default())
            .await
            .unwrap()
            .tools_available
    );
    l.library.shutdown().await;
}

#[tokio::test]
async fn category_folders_must_be_absolute() {
    let l = lib_with(FakeProber::default()).await;
    let bad = LibrarySettings {
        organize_by_category: true,
        folders: [(Category::Audio, "Music".to_owned())].into(),
    };
    assert!(matches!(
        l.library.update_settings(bad).await,
        Err(CoreError::Validation(_))
    ));
    assert_eq!(
        l.library.settings().await.unwrap(),
        LibrarySettings::default()
    );
}

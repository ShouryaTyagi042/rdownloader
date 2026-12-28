# ADR 0009: yt-dlp as a second engine; the manager routes by download kind

**Status:** accepted · 2026-12-28

## Context

Media pages (as opposed to direct file links) need extraction: reading the page to find formats, subtitles and playlists. Separate video and audio streams then need merging. yt-dlp does this, but it works very differently from aria2: one process per download, no RPC, and progress printed to the terminal.

## Decision

1. **A second `DownloadEngine`** (`crates/rdownloader-engine-ytdlp`) runs one yt-dlp process per download, with a queue capped by `maxConcurrentDownloads`.
   - Intermediate files go to `<destination>/.rdownloader-<ref>/` (`-P temp:`). The finished file moves to the destination (`-P home:`).
   - Pause sends SIGTERM, which leaves `.part` files, and resume re-runs with `--continue`. Cancel removes the folder.
   - Progress comes from `--progress-template` JSON lines. Measured: download progress arrives on stdout, but post-processing progress arrives on **stderr**, so both streams feed one parser. The final path comes from `--print after_move:`.
   - Stages: `extracting` (process started) → `downloading` (first bytes) → `processing` (merging or converting) → `completed`.
2. **Extraction** (`MediaExtractor`) runs `yt-dlp -J --flat-playlist --no-playlist`, with a 90 s timeout and capped output.
   - DRM-only formats are reported as `drm`, and DRM formats are never offered. Live streams are reported as `live`.
   - Failures map to categories (`unsupported`, `loginRequired`, `geoRestricted`, `drm`, `live`, `network`, `extractorOutdated`, `unavailable`, `timeout`, `toolMissing`) through `IpcError.reason`, so the UI can explain them.
3. **Safety of the command line.**
   - Every call passes `--ignore-config`, so a user's yt-dlp config (which could add `--exec`) is ignored.
   - The URL comes last, after `--`.
   - Format selectors, subtitle languages and audio formats are validated in the core against fixed character sets and enums, and are never interpreted by a shell.
   - Custom file names are escaped for yt-dlp's output templates (`%` becomes `%%`).
4. **One manager, several engines.**
   - `DownloadManager::with_engines` holds the file engine (aria2, first) and the media engine.
   - A request with `media` goes to yt-dlp. The engine is recorded per download (`download_engine_refs.engine`), and every operation routes by it.
   - Each engine has its own event loop. Recovery runs per engine on that engine's `Ready`, and startup is tracked per engine. Progress sampling and global stats cover all engines.
5. **Persistence.**
   - The chosen options (`downloads.media_options`) are saved so a media download can be resubmitted after a restart.
   - Display metadata goes into `media_metadata`: title, duration, size, codecs, thumbnail URL, extractor.
6. **Browser hand-off.** The `captureMedia` protocol command opens Media Capture in the app with the URL filled in. The extension can't choose formats: the user does that in the app.

## Consequences

- Real-tool tests: 8 integration tests against real yt-dlp and FFmpeg, using a clip FFmpeg generates and a local server. They cover extraction, downloads, MP3 conversion through the processing stage, pause/resume, cancel cleanup, the unsupported-URL error, missing tools, and a manager-driven media download.
- Thumbnails are remote images, so the app's content security policy now allows `https:`/`http:` **for images only**.
- yt-dlp's per-process speed limit means the global limit applies _per media download_. aria2 downloads share it properly.
- Keeping yt-dlp up to date matters: sites change, and `extractorOutdated` tells the user to update.

# ADR 0010: Playlists are stored and batch-queued as ordinary media downloads; names use our own template language

**Status:** accepted · 2026-12-28

## Context

Phase 5 adds whole-playlist downloads. That raises five questions:

- where the selection and per-entry state live;
- how a batch maps onto the existing download queue;
- how "already downloaded" is decided;
- how users name files without opening a path-traversal or command-injection hole;
- how one bad entry is kept from failing the whole batch.

## Decision

1. **Persistence (migration 0005).** Two tables hold playlists:
   - `playlists` has one row per source URL (`UNIQUE`). A re-import refreshes the row in place.
   - `playlist_items` has the key `(playlist_id, entry_id)`. It stores the position, title, duration, thumbnail, `selected`, `download_id` (FK, `ON DELETE SET NULL`) and `skip_reason`.
   - A re-import keeps the selection and download links. Entries that disappeared from the playlist are removed unless they have a download.
2. **A batch is N ordinary media downloads.** Each queued entry goes through `DownloadManager::add`, with `origin = playlist` and the same validation, queueing and restart recovery as a single media download.
   - The playlist only links the entries to their downloads.
   - Progress for the whole playlist is derived from those downloads in the UI. No separate playlist state machine can drift from the truth.
3. **Skipping (on by default).** Skip checks run in this order:
   - the linked download is still active → `inProgress`;
   - the linked download completed and its file still exists → `alreadyDownloaded`;
   - another non-removed download of the same URL is active or completed → `inProgress` or `duplicate`.
   - Failed, cancelled or removed downloads are retried, as is a completed one whose file was deleted.
   - With skipping turned off, every selected entry is queued again.
4. **Quality profiles, not raw selectors.** The batch picks a `QualityProfile` (`best`, `max2160`/`1080`/`720`/`480`, `audioOriginal`/`Mp3`/`M4a`). The backend maps the profile to a yt-dlp selector with fallbacks (e.g. `bv*[height<=720]+ba/b[height<=720]/bv*+ba/b`), so entries without that height still download.
5. **Naming templates are ours, not yt-dlp's `-o`.** Placeholders are `{index}`, `{title}`, `{id}` and `{playlist}` only.
   - Templates containing `/`, `\`, `..` or control characters are rejected, as are templates without a per-entry placeholder, which would make every file collide.
   - The backend renders the name itself: `index` is zero-padded to the playlist's width, and every value is sanitised. The result is passed as a plain filename, which yt-dlp escapes (`%` → `%%`).
   - No user text ever reaches yt-dlp's template engine, so its field expansion and expressions can't be used to read other fields or escape the folder.
   - The UI mirrors the same rules for live validation and a preview. The backend is authoritative.
6. **Partial failure.** Each entry is queued independently. The result lists `queued`, `skipped` and `failed` (with a message), and a failure never aborts the others. Download failures later surface per entry.
7. **No second extraction.** `import_playlist` reuses an extraction of the same URL from the last 10 minutes, keeping at most 4 in memory. `refresh: true` reads the page again.

## Consequences

- Playlist downloads appear in Downloads like any other download and can be paused, reordered or retried there.
- Defaults (`playlist.defaults` in `settings`) are edited in Settings and seeded into each batch.
- Only flat playlist metadata is stored. Entry thumbnails and durations depend on what the site's extractor returns.
- Subtitles for batches are stored in the defaults but not yet exposed in the UI.

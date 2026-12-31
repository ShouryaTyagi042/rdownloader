# ADR 0011: Media library processed by background workers; thumbnails served by id

**Status:** accepted · 2026-12-28

## Context

Phase 6 turns completed downloads into a searchable library. That needs:

- metadata from the file itself (ffprobe), thumbnails (ffmpeg), categories and duplicate detection;
- all of it without blocking commands or the UI, even for multi-gigabyte files;
- a way to show local thumbnails in the webview without letting it read arbitrary files.

## Decision

1. **`library_items` (migration 0006)** holds one row per completed download.
   - The download stays the source of truth for the file path; the library row adds processing state, metadata, category (plus a user override) and hashes.
   - Search uses an FTS5 table over title and file name (`unicode61`, diacritics removed). User text is turned into quoted prefix terms joined by `AND`, so FTS syntax can't be injected.
   - `media_metadata.content_hash` was unused and is dropped. Hashes cover non-media files too, so they live on the library row.
2. **`LibraryService`** follows the download manager's events.
   - A completion queues a job for **two bounded workers**.
   - Startup backfills downloads completed before this phase (or while the app was off) and re-queues anything still pending.
   - Each job: stat the file (missing → flagged), ffprobe (skipped for archives and documents), categorise, thumbnail, hash, optionally organise, save, and emit `library://changed`.
3. **Hashing never runs on async workers or the UI thread.**
   - A partial BLAKE3 hash (size + first and last MiB) is computed on Tokio's blocking pool.
   - The full-file BLAKE3 runs only when another item has the same size and partial hash. Files up to 2 MiB get the full hash at once.
   - Duplicates are items with an equal full hash.
4. **Categories** are decided in order:
   - images and documents by extension;
   - video or audio by the streams ffprobe reports (cover art isn't video), falling back to the extension without FFmpeg;
   - video becomes **course** from a course-like playlist title, a learning site, or "lecture/lesson/tutorial" in the title;
   - audio becomes **podcast** from "podcast", "episode N" or podcast hosts.

   A user override always wins and can be cleared.

5. **Organising** (off by default) moves _newly completed_ downloads into a user-chosen folder per category.
   - A playlist's own subfolder, or a subfolder of the default download folder, is kept, names never overwrite (" (1)" suffix), and subtitle sidecars move along.
   - The manager records the new path (`relocate_file`) so open, reveal and playlist skip checks keep working.
   - Downloads finished before the setting was turned on stay where they are.
6. **Thumbnails** are JPEGs, 320 px wide, in `<app data>/thumbnails/<download id>.jpg`:
   - a frame at 10% of the duration for video;
   - embedded cover art for audio;
   - a scaled copy for images.

   They're served by a custom `thumb:` URI scheme that accepts only `/<uuid>.jpg` and resolves the path itself. No file path is ever accepted from the webview, matching open/reveal (ADR 0007). The CSP allows `thumb:` for images only.

7. **External tools** run with fixed argument lists, the input after `-i`, timeouts (30 s probe, 45 s thumbnail), capped output and `kill_on_drop`. Without ffprobe the library still works: categories come from extensions, and the UI explains what's missing.
8. **Write transactions use `BEGIN IMMEDIATE`** (`Database::begin_write`).
   - With the library as a second writer, deferred transactions that read before writing hit `SQLITE_BUSY` immediately (WAL snapshot upgrade). This was found by the library tests.
   - Immediate transactions wait on `busy_timeout` instead.

## Consequences

- The library reflects downloads only: files added to folders by hand aren't indexed.
- Missing files are detected when the library is viewed. **Rescan** re-processes failed and missing items.
- Results are capped at 500 per view (up to 1000 via the API). Search and filters narrow it down.

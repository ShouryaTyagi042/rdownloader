# ADR 0012: Smart download management — rules at add time, holds, and an automation tick

**Status:** accepted · 2026-12-28

## Context

Phase 7 asks for:

- smart file names, automatic categorisation and duplicate prevention;
- scheduling and automatic queue prioritisation;
- retries with exponential backoff;
- low-disk warnings, network interruption handling and crash recovery;
- configurable rules (PDFs → Documents, audio → Music, a folder per site, skip existing files, limit bandwidth during certain hours), each enabled and disabled on its own.

## Decision

1. **Rules apply once, when a download is added** (`DownloadManager::plan_add`), before validation.
   - Conditions: sites (host or subdomain), file types, and categories, inferred from the extension, or for media from what's being downloaded, plus Phase 6's title and site hints.
   - Actions: folder (created if missing), skip if the file exists, per-download speed limit, priority (front or back of the queue).
   - Rules are evaluated in list order and the first enabled match wins _per action_. A folder the user chose explicitly always wins.
   - The applied rule names are stored on the download (`rule_name`) and shown.
   - Size conditions were left out: the size of a direct download is rarely known before it starts.
2. **Bandwidth schedules are separate from rules.** They are time windows (weekdays, start/end in local time, overnight supported) that cap the _global_ limit. The tightest active schedule wins and is combined with the user's limit (0 = unlimited). Each schedule has its own on/off switch.
3. **Duplicate prevention** (on by default):
   - Adding a link that's already queued or downloading, or completed with its file still present, fails with `DUPLICATE` and a reason.
   - The UI offers "Download anyway" (`allowDuplicate`). Playlist batches pass `allowDuplicate`, because they apply their own skip rules (ADR 0010).
4. **Smart file names:**
   - Direct downloads without a name get one from the URL: percent-decoded, query dropped, sanitised.
   - Generic or script names (`download`, `get.php`) are left to the server's `Content-Disposition`.
   - Any name that already exists becomes `name (1).ext`, so nothing is overwritten.
5. **Holds** (`downloads.hold_reason`: `schedule`, `offline`, `lowDisk`) are pauses made by the app, distinct from the user's.
   - Automation only releases its own holds.
   - If the user pauses a held download, it becomes their pause; if they resume it, it runs anyway.
   - Scheduled downloads (`scheduledAt`) are held from the start.
6. **Automatic retries:**
   - After a _transient_ failure (aria2 timeout, network, DNS, 5xx, overload; yt-dlp network or timeout), a retry is planned at base × 2^(n−1), capped, with ±20% jitter.
   - `retry_count`, `retry_max` and `next_retry_at` are persisted, so planned retries survive restarts.
   - Permanent errors (404, disk full, unsupported) are never retried automatically. A manual retry resets the budget.
   - aria2's own per-connection retries (`max-tries`) still run first.
7. **The automation tick** runs every 15 s; tests call `automation_tick(now)` directly. It:
   - holds active downloads while offline and releases them when the network returns;
   - starts scheduled downloads that are due;
   - runs retries that are due (not while offline);
   - holds downloads on disks with less free space than the threshold, releasing them at threshold × 1.1 so they don't flap;
   - applies the active bandwidth schedule;
   - emits `automation://status` when anything changed.
8. **Network detection is local:** a non-loopback interface with a routable address. Nothing is sent to a "connectivity check" server, for privacy. A dead link behind a live interface surfaces as transient errors, which the backoff handles. Free space comes from `fs4`. Both sit behind `SystemProbe`, so tests simulate them.
9. **Crash recovery:**
   - A `session.lock` marker in the app data folder is written at start and removed on clean exit.
   - Finding it means the last session crashed. Recovery already resubmits unfinished downloads (ADR 0006); now the UI reports it ("2 unfinished downloads were resumed").
   - Panics are logged before the default handler runs.
10. **Prioritisation:** single downloads (manual or from the extension) jump ahead of queued playlist items when that setting is on (the default). Rules can force high or low priority.

## Consequences

- Rules don't re-apply to downloads that already exist. Changing a rule affects new downloads only.
- Times for schedules use the computer's local time zone.
- Holding a download pauses it in the engine. A download that was mid-transfer resumes from where it stopped.

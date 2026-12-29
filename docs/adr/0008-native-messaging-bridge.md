# ADR 0008: Native messaging through a host binary and an authenticated local socket

**Status:** accepted · 2026-12-28

## Context

The Chrome extension must send downloads to the desktop app and receive progress, without exposing a download API to web pages or other local programs.

Chrome's Native Messaging starts a _new_ host process per `connectNative` and talks to it over stdio. The app is a separate, long-running process that owns aria2.

## Decision

```text
extension service worker ─connectNative (framed JSON)─► rdownloader-host ─NDJSON over a Unix socket─► app bridge ─► DownloadManager
```

1. **A separate host binary** (`crates/rdownloader-host`) relays messages. It contains no download logic.
2. **Socket location.** The socket lives in `/tmp/rdownloader-<uid>/`, mode 0700, owned by the user.
   - macOS caps Unix socket paths at 104 bytes, and the app-data path is too long.
   - The folder is refused if another user owns it, if it is a symlink, or if its permissions can't be tightened.
   - The socket and token files are both 0600.
3. **Three gates before any command.**
   - The peer user ID must equal ours (`SO_PEERCRED`/`getpeereid`).
   - The host's first line must carry the current token, a 256-bit random value rewritten on every app start and compared in constant time.
   - The protocol version must match.
   - Failures get a typed error and the connection is closed.
4. **A closed command set**, validated in the host _and_ again in the app:
   - commands: `ping`, `addDownload`, `listDownloads`, `pause`, `resume`, `cancel`, `subscribe`;
   - unknown fields are rejected at every level;
   - ids are bounded; messages are capped at 64 KB and socket lines at 512 KB;
   - `addDownload` accepts **no destination folder and no headers**, only `url`, `filename`, `referrer` (sent as `Referer`), `pageUrl`, `startPaused` and `subfolder`. A compromised extension can't choose where files go or inject credentials. `subfolder` (added for all-tabs batches) is one plain folder name, created inside the app's default download folder; separators, a leading dot and control characters are refused on both sides, so it can't leave that folder.
5. **Origin check.** The host checks Chrome's caller origin argument against the dev extension ID, which is fixed by the manifest `key`, plus any IDs in `RDOWNLOADER_ALLOWED_ORIGINS`. This duplicates the manifest's `allowed_origins` as defence in depth.
6. **Extension-internal trust.**
   - The manifest has no `externally_connectable`, so web pages can't message the extension.
   - The service worker accepts popup commands only from our popup URL (`sender.url`, which Chrome sets).
   - Content scripts may only send page-media hints, which are validated with Zod.
7. **Least privilege.**
   - Broad host access (`<all_urls>`, needed for network detection) is an _optional_ permission granted from the popup.
   - Page scanning otherwise uses `activeTab` and `scripting` on the tab where the user opened the popup.
8. **Reconnect.** While the extension is subscribed, the host retries the app every 2 s and reports `connection: {connected}` events. The popup shows _app offline_ versus _host missing_ separately.
9. **Platform scope.** Windows (named pipes and registry registration) is not implemented. The bridge and host are `cfg(unix)`, and the gap is documented for Phase 8.

## Consequences

- Shared JSON fixtures (`packages/shared/fixtures/protocol/requests.json`) are checked by both the Rust parser and the Zod schema, so the two validators can't drift silently.
- End-to-end evidence:
  - the real host binary, bridge, manager and real aria2 (Rust);
  - the real extension in Chromium, the real host and a headless backend with real aria2 (Playwright).
- The extension's Playwright tests load a test copy of the manifest with host access pre-granted, because Playwright can't click browser chrome. Production keeps it optional.
- The development host is registered with `scripts/register-native-host.sh`. Packaging the host inside the `.app` and registering it at install time is Phase 8.

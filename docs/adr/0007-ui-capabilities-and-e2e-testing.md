# ADR 0007: Open/reveal by id only, and UI end-to-end tests in WebKit

**Status:** accepted · 2026-12-28

## Context

Phase 2 adds "Open" and "Show in Finder", a folder picker, and needs UI end-to-end tests.

- Tauri's opener plugin can give the page permission to open _any_ path. A compromised or buggy page could then launch arbitrary files.
- `tauri-driver` (WebDriver for Tauri) supports Linux and Windows only, so it can't drive the app on macOS, the primary platform.

## Decision

1. **Open and reveal are Rust commands that take a download id.**
   - `open_download` and `reveal_download` look the download up, require `completed`, check the file still exists, then call the opener plugin _from Rust_.
   - The page gets **no** opener permission. The only new page permission is `dialog:allow-open`, for the folder picker.
2. **Removing never deletes the user's file.** `remove_download` hides a completed, cancelled or failed row (`removed_at`) and keeps its history. For failed downloads it also cleans up the engine-reported partial and control files, only inside the destination folder. Deleting finished files (ideally to the Trash) is deferred, because doing it safely needs a trash API.
3. **Queue order is a stored priority.** "Move to top/bottom" and "Start now" set `priority` and call `aria2.changePosition`. Recovery resubmits in `priority DESC, created_at ASC` order, so the order survives restarts.
4. **UI end-to-end tests run in Playwright WebKit**, the engine behind Tauri's macOS window, against a **test-only fake backend**:
   - `tests/e2e/harness/index.html` loads `fake-backend.ts` and then the real `src/main.tsx`.
   - The fake uses Tauri's official `mockIPC` (with event mocking) and the generated contract types, so the real UI code runs unchanged.
   - The production build only includes `index.html`, so the harness never ships.
5. **The split of responsibilities is explicit.**
   - Playwright covers UI behaviour: dialog, filters, search, keyboard, live progress rendering, menus.
   - The Rust integration and end-to-end tests cover real engine behaviour against real aria2.
   - The fake backend is not evidence that the engine works.

## Consequences

- Playwright needs the WebKit browser: `pnpm --filter @rdownloader/desktop exec playwright install webkit`.
- The fake backend must follow command and event changes. TypeScript catches shape drift because it uses the generated types, but behaviour drift is possible. The Tauri mock-runtime IPC tests (`commands.rs`) check the real command layer.
- Tests that drive the real `.app` window still need macOS Accessibility permission or a future macOS WebDriver. This is a known gap.

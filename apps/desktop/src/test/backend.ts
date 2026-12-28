/**
 * Test double for the IPC boundary. Test files activate the manual mocks in
 * `src/lib/ipc/__mocks__/` and configure them here:
 *
 *   vi.mock("@/lib/ipc/commands");
 *   vi.mock("@/lib/ipc/events");
 *   beforeEach(() => { installBackend(); });
 *
 * Everything above the IPC layer (stores, models, components) runs for real.
 */
import type { DownloadTask, EngineHealth, ProgressEvent } from "@rdownloader/shared";
import { vi } from "vitest";

import * as commands from "@/lib/ipc/commands";
import * as events from "@/lib/ipc/events";
import { resetCaptureStore } from "@/stores/capture-store";
import { resetDownloadsStore } from "@/stores/downloads-store";
import { resetPlaylistStore } from "@/stores/playlist-store";

export function makeTask(overrides: Partial<Record<string, unknown>> = {}): DownloadTask {
  return {
    id: "00000000-0000-4000-8000-000000000001",
    url: "https://example.com/files/archive.zip",
    filename: "archive.zip",
    destinationDir: "/Users/me/Downloads",
    filePath: null,
    totalBytes: 1000,
    downloadedBytes: 0,
    origin: "manual",
    createdAt: "2026-12-28T10:00:00Z",
    startedAt: null,
    priority: 0,
    kind: "file",
    title: null,
    thumbnail: null,
    status: "queued",
    ...overrides,
  };
}

export interface Backend {
  emitTask: (task: DownloadTask) => void;
  emitProgress: (event: ProgressEvent) => void;
  emitHealth: (health: EngineHealth) => void;
  emitRemoved: (id: string) => void;
  emitCapture: (url: string) => void;
}

export function installBackend(
  options: { tasks?: DownloadTask[]; health?: EngineHealth } = {},
): Backend {
  const handlers: {
    task?: (t: DownloadTask) => void;
    progress?: (p: ProgressEvent) => void;
    health?: (h: EngineHealth) => void;
    removed?: (id: string) => void;
    capture?: (url: string) => void;
  } = {};
  const unlisten = () => undefined;
  resetDownloadsStore();
  resetCaptureStore();
  resetPlaylistStore();

  vi.mocked(events.onTaskChanged).mockImplementation((h) => {
    handlers.task = h;
    return Promise.resolve(unlisten);
  });
  vi.mocked(events.onProgress).mockImplementation((h) => {
    handlers.progress = h;
    return Promise.resolve(unlisten);
  });
  vi.mocked(events.onEngineHealth).mockImplementation((h) => {
    handlers.health = h;
    return Promise.resolve(unlisten);
  });

  vi.mocked(events.onRemoved).mockImplementation((h) => {
    handlers.removed = h;
    return Promise.resolve(unlisten);
  });

  vi.mocked(events.onCaptureRequest).mockImplementation((h) => {
    handlers.capture = h;
    return Promise.resolve(unlisten);
  });
  vi.mocked(commands.getMediaHealth).mockResolvedValue({ state: "running", version: "2026.12.12" });

  vi.mocked(commands.listPlaylists).mockResolvedValue([]);
  vi.mocked(commands.getPlaylistDefaults).mockResolvedValue({
    profile: "best",
    nameTemplate: "{index} - {title}",
    subfolder: true,
    skipExisting: true,
    subtitles: [],
  });
  vi.mocked(commands.listDownloads).mockResolvedValue(options.tasks ?? []);
  vi.mocked(commands.getEngineHealth).mockResolvedValue(
    options.health ?? { state: "running", version: "1.37.0" },
  );
  vi.mocked(commands.getAppInfo).mockResolvedValue({
    name: "RDownloader",
    version: "0.1.0",
    databasePath: "/data/rdownloader.db",
    schemaVersion: 2,
  });
  vi.mocked(commands.getEngineSettings).mockResolvedValue({
    maxConcurrentDownloads: 3,
    connectionsPerDownload: 8,
    maxConnectionsPerServer: 8,
    minSplitSizeMib: 4,
    maxOverallDownloadLimitBps: 0,
    maxTries: 5,
    retryWaitSecs: 10,
    resumeOnStartup: true,
    defaultDownloadDir: null,
  });

  return {
    emitTask: (t) => handlers.task?.(t),
    emitProgress: (p) => handlers.progress?.(p),
    emitHealth: (h) => handlers.health?.(h),
    emitRemoved: (id) => handlers.removed?.(id),
    emitCapture: (url) => handlers.capture?.(url),
  };
}

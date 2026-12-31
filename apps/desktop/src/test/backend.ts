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
import type {
  AutomationSettings,
  AutomationStatus,
  DownloadTask,
  EngineHealth,
  LibraryItem,
  LibraryPage,
  ProgressEvent,
} from "@rdownloader/shared";
import { vi } from "vitest";

import * as commands from "@/lib/ipc/commands";
import * as events from "@/lib/ipc/events";
import type { CaptureRequest } from "@/lib/ipc/events";
import { resetCaptureStore } from "@/stores/capture-store";
import { resetDownloadsStore } from "@/stores/downloads-store";
import { resetAutomationStore } from "@/stores/automation-store";
import { resetLibraryStore } from "@/stores/library-store";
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

export function automationStatus(overrides: Partial<AutomationStatus> = {}): AutomationStatus {
  return {
    online: true,
    lowDisk: [],
    scheduleLimitBps: null,
    activeSchedule: null,
    recoveredAfterCrash: false,
    recoveredDownloads: 0,
    scheduled: 0,
    retrying: 0,
    checkedAt: null,
    ...overrides,
  };
}

export function automationSettings(
  overrides: Partial<AutomationSettings> = {},
): AutomationSettings {
  return {
    preventDuplicates: true,
    autoRetry: true,
    maxRetries: 5,
    retryBaseSecs: 30,
    retryMaxSecs: 1800,
    pauseWhenOffline: true,
    lowDiskMib: 1024,
    prioritizeSingleDownloads: true,
    ...overrides,
  };
}

export function emptyLibraryPage(): LibraryPage {
  return {
    items: [],
    total: 0,
    counts: {
      all: 0,
      video: 0,
      audio: 0,
      podcast: 0,
      course: 0,
      image: 0,
      document: 0,
      other: 0,
      duplicates: 0,
    },
    recent: [],
    pending: 0,
    toolsAvailable: true,
  };
}

export function makeLibraryItem(overrides: Partial<LibraryItem> = {}): LibraryItem {
  return {
    id: "00000000-0000-4000-8000-0000000000a1",
    title: "Big Buck Bunny",
    filename: "Big Buck Bunny.mp4",
    filePath: "/Users/me/Downloads/Big Buck Bunny.mp4",
    sourceUrl: "https://video.example/bbb",
    extractor: "Example",
    category: "video",
    categoryOverridden: false,
    status: "ready",
    error: null,
    missing: false,
    sizeBytes: 340_000_000,
    container: "mov,mp4,m4a",
    duration: 596,
    width: 1920,
    height: 1080,
    vcodec: "h264",
    acodec: "aac",
    bitrate: 4_500_000,
    hasThumbnail: true,
    duplicateCount: 0,
    addedAt: "2026-12-28T10:00:00Z",
    updatedAt: "2026-12-28T10:00:05Z",
    ...overrides,
  };
}

export interface Backend {
  emitTask: (task: DownloadTask) => void;
  emitProgress: (event: ProgressEvent) => void;
  emitHealth: (health: EngineHealth) => void;
  emitRemoved: (id: string) => void;
  emitCapture: (url: string, pageUrl?: string) => void;
  emitLibrary: (id: string | null) => void;
  emitAutomation: (status: AutomationStatus) => void;
}

export function installBackend(
  options: { tasks?: DownloadTask[]; health?: EngineHealth } = {},
): Backend {
  const handlers: {
    task?: (t: DownloadTask) => void;
    progress?: (p: ProgressEvent) => void;
    health?: (h: EngineHealth) => void;
    removed?: (id: string) => void;
    capture?: (request: CaptureRequest) => void;
    library?: (id: string | null) => void;
    automation?: (status: AutomationStatus) => void;
  } = {};
  const unlisten = () => undefined;
  resetDownloadsStore();
  resetCaptureStore();
  resetPlaylistStore();
  resetLibraryStore();
  resetAutomationStore();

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

  vi.mocked(events.onLibraryChanged).mockImplementation((h) => {
    handlers.library = h;
    return Promise.resolve(unlisten);
  });
  vi.mocked(events.onAutomationStatus).mockImplementation((h) => {
    handlers.automation = h;
    return Promise.resolve(unlisten);
  });
  vi.mocked(commands.getAutomationStatus).mockResolvedValue(automationStatus());
  vi.mocked(commands.getAutomationSettings).mockResolvedValue(automationSettings());
  vi.mocked(commands.listRules).mockResolvedValue([]);
  vi.mocked(commands.listSchedules).mockResolvedValue([]);
  vi.mocked(commands.listLibrary).mockResolvedValue(emptyLibraryPage());
  vi.mocked(commands.getLibrarySettings).mockResolvedValue({
    organizeByCategory: false,
    folders: {},
  });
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
  vi.mocked(commands.getSlowMode).mockResolvedValue({ enabled: false, limitBps: 2 * 1024 * 1024 });
  vi.mocked(commands.setSlowMode).mockImplementation((slowMode) => Promise.resolve(slowMode));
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
    emitCapture: (url, pageUrl) => handlers.capture?.(pageUrl ? { url, pageUrl } : { url }),
    emitLibrary: (id) => handlers.library?.(id),
    emitAutomation: (status) => handlers.automation?.(status),
  };
}

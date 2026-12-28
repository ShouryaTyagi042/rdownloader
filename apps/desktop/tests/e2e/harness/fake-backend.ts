/**
 * TEST-ONLY in-page stand-in for the Rust backend, used by Playwright.
 *
 * It answers the same Tauri commands with the same shapes (types come from
 * the generated contracts) and emits the same events, so the real UI code
 * runs unmodified. It is loaded only by `tests/e2e/harness/index.html` and
 * is never part of the production build (Vite builds `index.html` only).
 */
import type {
  AddDownloadRequest,
  DownloadTask,
  EngineHealth,
  EngineSettings,
  ProgressEvent,
} from "@rdownloader/shared";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";

type Args = Record<string, unknown>;

const settings: EngineSettings = {
  maxConcurrentDownloads: 3,
  connectionsPerDownload: 8,
  maxConnectionsPerServer: 8,
  minSplitSizeMib: 4,
  maxOverallDownloadLimitBps: 0,
  maxTries: 5,
  retryWaitSecs: 10,
  resumeOnStartup: true,
  defaultDownloadDir: null,
};
const health: EngineHealth = { state: "running", version: "1.37.0 (e2e fake)" };
const tasks = new Map<string, DownloadTask>();
const calls: { cmd: string; args: Args }[] = [];
let seq = 0;

function fail(code: string, message: string): never {
  // The real backend rejects with this shape; `toIpcError` understands it.
  // eslint-disable-next-line @typescript-eslint/only-throw-error
  throw { code, message };
}

function get(args: Args): DownloadTask {
  const task = tasks.get(String(args.id));
  if (!task) fail("NOT_FOUND", `download ${String(args.id)} does not exist`);
  return task;
}

function put(task: DownloadTask): DownloadTask {
  tasks.set(task.id, task);
  void emit("downloads://task", task);
  return task;
}

function base(task: DownloadTask) {
  const keys = [
    "id",
    "url",
    "filename",
    "destinationDir",
    "filePath",
    "totalBytes",
    "downloadedBytes",
    "origin",
    "createdAt",
    "startedAt",
    "priority",
    "kind",
    "title",
    "thumbnail",
  ] as const;
  return Object.fromEntries(keys.map((k) => [k, task[k]])) as Pick<
    DownloadTask,
    (typeof keys)[number]
  >;
}

function add(request: AddDownloadRequest): DownloadTask {
  let url: URL;
  try {
    url = new URL(request.url);
  } catch {
    fail("VALIDATION", "URL is not valid");
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    fail("VALIDATION", "only http and https URLs are supported");
  }
  seq += 1;
  const priorities = [...tasks.values()].map((t) => t.priority);
  const priority = request.queuePosition === "front" ? Math.max(0, ...priorities) + 1 : 0;
  const common = {
    id: `00000000-0000-4000-8000-${String(seq).padStart(12, "0")}`,
    url: request.url,
    filename: request.filename ?? url.pathname.split("/").pop() ?? null,
    destinationDir: request.destinationDir ?? "/Users/e2e/Downloads",
    filePath: null,
    totalBytes: null,
    downloadedBytes: 0,
    origin: request.origin ?? "manual",
    createdAt: new Date(Date.UTC(2026, 11, 28, 10, 0, seq)).toISOString(),
    startedAt: null,
    priority,
    kind: "file",
    title: null,
    thumbnail: null,
  } as const;
  const media = request.media
    ? { kind: "media" as const, title: request.mediaInfo?.title ?? null, thumbnail: null }
    : {};
  return put(
    request.startPaused
      ? { ...common, ...media, status: "paused", byUser: true, note: null }
      : { ...common, ...media, status: "queued" },
  );
}

function handle(cmd: string, args: Args): unknown {
  calls.push({ cmd, args });
  switch (cmd) {
    case "list_downloads":
      return [...tasks.values()].reverse();
    case "engine_health":
      return health;
    case "get_engine_settings":
      return settings;
    case "update_engine_settings":
      Object.assign(settings, args.settings);
      return settings;
    case "app_info":
      return {
        name: "RDownloader",
        version: "0.1.0",
        databasePath: "/e2e/rdownloader.db",
        schemaVersion: 3,
      };
    case "add_download":
      return add(args.request as AddDownloadRequest);
    case "pause_download": {
      const t = get(args);
      return put({ ...base(t), status: "paused", byUser: true, note: null });
    }
    case "resume_download":
      return put({ ...base(get(args)), status: "queued" });
    case "cancel_download":
      return put({ ...base(get(args)), status: "cancelled" });
    case "retry_download":
      return put({ ...base(get(args)), status: "queued" });
    case "move_download": {
      const t = get(args);
      const others = [...tasks.values()].filter((x) => x.id !== t.id).map((x) => x.priority);
      const priority =
        args.position === "front" ? Math.max(0, ...others) + 1 : Math.min(0, ...others) - 1;
      return put({ ...t, priority });
    }
    case "remove_download":
      get(args);
      tasks.delete(String(args.id));
      void emit("downloads://removed", args.id);
      return null;
    case "pause_all": {
      let n = 0;
      for (const t of tasks.values()) {
        if (t.status === "queued" || t.status === "downloading") {
          put({ ...base(t), status: "paused", byUser: true, note: null });
          n += 1;
        }
      }
      return n;
    }
    case "resume_all": {
      let n = 0;
      for (const t of tasks.values()) {
        if (t.status === "paused") {
          put({ ...base(t), status: "queued" });
          n += 1;
        }
      }
      return n;
    }
    case "open_download":
    case "reveal_download":
      if (get(args).status !== "completed") fail("INVALID_STATE", "download is not completed");
      return null;
    case "media_health":
      return { state: "running", version: "2026.12.12 (e2e fake)" };
    case "extract_media": {
      const url = String(args.url);
      if (!url.includes("video.example")) {
        // Same shape as the backend's EXTRACTION error.
        fail("EXTRACTION", "This site or link isn't supported for media extraction.");
      }
      return {
        title: "Sintel",
        thumbnail: null,
        duration: 888,
        webpageUrl: url,
        extractor: "Example",
        uploader: "Blender",
        formats: [
          {
            id: "140",
            kind: "audioOnly",
            ext: "m4a",
            width: null,
            height: null,
            fps: null,
            vcodec: null,
            acodec: "mp4a.40.2",
            tbr: 128,
            filesize: 14000000,
            filesizeIsEstimate: false,
            note: null,
          },
          {
            id: "137",
            kind: "videoOnly",
            ext: "mp4",
            width: 1920,
            height: 1080,
            fps: 24,
            vcodec: "avc1.640028",
            acodec: null,
            tbr: 3000,
            filesize: 330000000,
            filesizeIsEstimate: false,
            note: null,
          },
        ],
        subtitles: [{ language: "en", name: "English", automatic: false }],
        playlist: null,
      };
    }
    case "plugin:dialog|open":
      return "/Users/e2e/Picked Folder";
    default:
      fail("INTERNAL", `fake backend: unknown command ${cmd}`);
  }
}

mockIPC((cmd, args) => handle(cmd, (args ?? {}) as Args), { shouldMockEvents: true });

/** Control surface for Playwright (`page.evaluate`). */
const e2e = {
  calls,
  /** Engine starts transferring a download. */
  start(id: string, totalBytes: number) {
    const t = tasks.get(id);
    if (!t) return;
    put({
      ...base(t),
      totalBytes,
      startedAt: new Date().toISOString(),
      status: "downloading",
      speedBps: 0,
      connections: 0,
    });
  },
  progress(id: string, downloadedBytes: number, speedBps: number) {
    const t = tasks.get(id);
    if (t?.status !== "downloading") return;
    tasks.set(id, { ...t, downloadedBytes, speedBps, connections: 4 });
    const event: ProgressEvent = {
      updates: [{ id, downloadedBytes, totalBytes: t.totalBytes, speedBps, connections: 4 }],
      stats: { downloadSpeedBps: speedBps, active: 1, waiting: 0, stopped: 0 },
    };
    void emit("downloads://progress", event);
  },
  complete(id: string) {
    const t = tasks.get(id);
    if (!t) return;
    put({
      ...base(t),
      downloadedBytes: t.totalBytes ?? t.downloadedBytes,
      filePath: `${t.destinationDir}/${t.filename ?? "file"}`,
      status: "completed",
      completedAt: new Date().toISOString(),
    });
  },
  fail(id: string, message: string) {
    const t = tasks.get(id);
    if (!t) return;
    put({ ...base(t), status: "failed", error: { code: "aria2:3", message } });
  },
};

declare global {
  interface Window {
    __e2e: typeof e2e;
  }
}
window.__e2e = e2e;

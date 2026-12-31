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
  AutomationSettings,
  BandwidthSchedule,
  DownloadRule,
  DownloadTask,
  EngineHealth,
  EngineSettings,
  LibraryItem,
  LibraryQuery,
  LibrarySettings,
  PlaylistDefaults,
  PlaylistDownloadRequest,
  PlaylistDownloadResult,
  PlaylistView,
  ProgressEvent,
  SkipReason,
  SlowMode,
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
let slowMode: SlowMode = { enabled: false, limitBps: 2 * 1024 * 1024 };
const health: EngineHealth = { state: "running", version: "1.37.0 (e2e fake)" };
const tasks = new Map<string, DownloadTask>();
const calls: { cmd: string; args: Args }[] = [];
let seq = 0;
const playlists = new Map<string, PlaylistView>();
let playlistDefaults: PlaylistDefaults = {
  profile: "best",
  nameTemplate: "{index} - {title}",
  subfolder: true,
  skipExisting: true,
  subtitles: [],
};
/** A small library, as the backend's workers would have produced it. */
function libraryItem(n: number, overrides: Partial<LibraryItem>): LibraryItem {
  return {
    id: `00000000-0000-4000-8000-00000000a${String(n).padStart(3, "0")}`,
    title: "",
    filename: "",
    filePath: null,
    sourceUrl: "https://video.example/x",
    extractor: null,
    category: "other",
    categoryOverridden: false,
    status: "ready",
    error: null,
    missing: false,
    sizeBytes: 1_000_000,
    container: null,
    duration: null,
    width: null,
    height: null,
    vcodec: null,
    acodec: null,
    bitrate: null,
    // The e2e harness can't serve the app's thumb: scheme.
    hasThumbnail: false,
    duplicateCount: 0,
    addedAt: new Date(Date.UTC(2026, 11, 28, 9, n)).toISOString(),
    updatedAt: new Date(Date.UTC(2026, 11, 28, 9, n)).toISOString(),
    ...overrides,
  };
}
const library: LibraryItem[] = [
  libraryItem(1, {
    title: "Sintel",
    filename: "Sintel.mp4",
    category: "video",
    duration: 888,
    width: 1920,
    height: 1080,
    sizeBytes: 330_000_000,
  }),
  libraryItem(2, {
    title: "Tears of Steel",
    filename: "Tears of Steel.mp4",
    category: "video",
    duration: 734,
    width: 1280,
    height: 720,
    duplicateCount: 1,
  }),
  libraryItem(3, {
    title: "Tears of Steel (copy)",
    filename: "Tears of Steel (1).mp4",
    category: "video",
    duration: 734,
    width: 1280,
    height: 720,
    duplicateCount: 1,
  }),
  libraryItem(4, {
    title: "Open Source Podcast Episode 12",
    filename: "ep12.mp3",
    category: "podcast",
    duration: 2700,
  }),
  libraryItem(5, { title: "Rust manual", filename: "rust.pdf", category: "document" }),
];
let librarySettings: LibrarySettings = { organizeByCategory: false, folders: {} };

function listLibrary(q: LibraryQuery) {
  const words = (q.search ?? "").toLowerCase().split(/\W+/).filter(Boolean);
  const matches = library.filter((i) =>
    words.every((w) =>
      `${i.title} ${i.filename}`
        .toLowerCase()
        .split(/\W+/)
        .some((t) => t.startsWith(w)),
    ),
  );
  const counts = {
    all: 0,
    video: 0,
    audio: 0,
    podcast: 0,
    course: 0,
    image: 0,
    document: 0,
    other: 0,
    duplicates: 0,
  };
  for (const i of matches) {
    counts.all += 1;
    counts[i.category] += 1;
    if (i.duplicateCount > 0) counts.duplicates += 1;
  }
  const items = matches
    .filter((i) => (q.category ? i.category === q.category : true))
    .filter((i) => (q.duplicatesOnly ? i.duplicateCount > 0 : true))
    .sort((a, b) =>
      q.sort === "title" ? a.title.localeCompare(b.title) : b.addedAt.localeCompare(a.addedAt),
    );
  const recent = [...library].sort((a, b) => b.addedAt.localeCompare(a.addedAt)).slice(0, 8);
  return { items, total: items.length, counts, recent, pending: 0, toolsAvailable: true };
}

let automationSettings: AutomationSettings = {
  preventDuplicates: true,
  autoRetry: true,
  maxRetries: 5,
  retryBaseSecs: 30,
  retryMaxSecs: 1800,
  pauseWhenOffline: true,
  lowDiskMib: 1024,
  prioritizeSingleDownloads: true,
};
let rules: DownloadRule[] = [];
let schedules: BandwidthSchedule[] = [];
let ruleSeq = 0;

/** Simplified mirror of the backend's rule evaluation (folder + name only). */
function applyRules(request: AddDownloadRequest): { dir?: string; ruleName?: string } {
  const url = new URL(request.url);
  const ext = (request.filename ?? url.pathname.split("/").pop() ?? "")
    .split(".")
    .pop()
    ?.toLowerCase();
  for (const rule of rules) {
    if (!rule.enabled || !rule.actions.folder) continue;
    const c = rule.conditions;
    const site =
      c.domains.length === 0 ||
      c.domains.some((d) => url.hostname === d || url.hostname.endsWith(`.${d}`));
    const type = c.extensions.length === 0 || (ext !== undefined && c.extensions.includes(ext));
    if (site && type) return { dir: rule.actions.folder, ruleName: rule.name };
  }
  return {};
}

const PLAYLIST_TITLES = ["Sintel", "Tears of Steel", "Cosmos Laundromat"];

function playlistFor(url: string): PlaylistView {
  const existing = [...playlists.values()].find((p) => p.sourceUrl === url);
  if (existing) return existing;
  const view: PlaylistView = {
    id: `pl-${String(playlists.size + 1)}`,
    sourceUrl: url,
    title: "Open Movies",
    extractor: "Example",
    thumbnail: null,
    entryCount: PLAYLIST_TITLES.length,
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
    items: PLAYLIST_TITLES.map((title, i) => ({
      entryId: `m${String(i + 1)}`,
      position: i + 1,
      url: `https://video.example/watch?v=m${String(i + 1)}`,
      title,
      duration: 600 + i * 60,
      thumbnail: null,
      selected: true,
      downloadId: null,
      skipReason: null,
    })),
  };
  playlists.set(view.id, view);
  return view;
}

/** Simplified mirror of `DownloadManager::download_playlist`. */
function downloadPlaylist(req: PlaylistDownloadRequest): PlaylistDownloadResult {
  const view = playlists.get(req.playlistId);
  if (!view) fail("NOT_FOUND", `playlist ${req.playlistId} does not exist`);
  const chosen = new Set(req.entryIds ?? view.items.map((i) => i.entryId));
  const result: PlaylistDownloadResult = { queued: [], skipped: [], failed: [] };
  const template = req.nameTemplate ?? playlistDefaults.nameTemplate;
  const items = view.items.map((item) => {
    const next = { ...item, selected: chosen.has(item.entryId) };
    if (!next.selected) return next;
    const linked = item.downloadId ? tasks.get(item.downloadId) : undefined;
    if ((req.skipExisting ?? true) && linked) {
      const reason: SkipReason = linked.status === "completed" ? "alreadyDownloaded" : "inProgress";
      result.skipped.push({ entryId: item.entryId, reason });
      return { ...next, skipReason: reason };
    }
    const name = template
      .replaceAll("{index}", String(item.position).padStart(2, "0"))
      .replaceAll("{title}", item.title ?? item.entryId)
      .replaceAll("{id}", item.entryId)
      .replaceAll("{playlist}", view.title);
    const task = add({
      url: item.url,
      filename: name,
      destinationDir: `/Users/e2e/Downloads/${view.title}`,
      media: { format: "bv*+ba/b", subtitles: [] },
      mediaInfo: { title: item.title ?? item.entryId, extractor: "Example" },
      origin: "playlist",
      queuePosition: "back",
    });
    result.queued.push({ entryId: item.entryId, downloadId: task.id });
    return { ...next, downloadId: task.id, skipReason: null };
  });
  playlists.set(view.id, { ...view, items, updatedAt: new Date().toISOString() });
  return result;
}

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
  if (automationSettings.preventDuplicates && !request.allowDuplicate) {
    const existing = [...tasks.values()].find(
      (t) => t.url === request.url && t.status !== "cancelled",
    );
    if (existing) {
      const message = "This link is already in your downloads.";
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      throw {
        code: "DUPLICATE",
        message,
        duplicate: { reason: "inProgress", existingId: existing.id, path: null, message },
      };
    }
  }
  const ruled = request.destinationDir ? {} : applyRules(request);
  seq += 1;
  const priorities = [...tasks.values()].map((t) => t.priority);
  const priority = request.queuePosition === "front" ? Math.max(0, ...priorities) + 1 : 0;
  const common = {
    id: `00000000-0000-4000-8000-${String(seq).padStart(12, "0")}`,
    url: request.url,
    filename: request.filename ?? url.pathname.split("/").pop() ?? null,
    destinationDir: request.destinationDir ?? ruled.dir ?? "/Users/e2e/Downloads",
    ...(ruled.ruleName ? { ruleName: ruled.ruleName } : {}),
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
    case "get_slow_mode":
      return slowMode;
    case "set_slow_mode":
      slowMode = args.slowMode as SlowMode;
      return slowMode;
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
      if (url.includes("list=")) {
        return {
          title: "Open Movies",
          thumbnail: null,
          duration: null,
          webpageUrl: url,
          extractor: "Example",
          uploader: null,
          formats: [],
          subtitles: [],
          playlist: { title: "Open Movies", count: 3, entries: [] },
        };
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
    case "import_playlist":
      return playlistFor(String(args.url));
    case "get_playlist": {
      const view = playlists.get(String(args.id));
      if (!view) fail("NOT_FOUND", `playlist ${String(args.id)} does not exist`);
      return view;
    }
    case "list_playlists":
      return [...playlists.values()].map((p) => ({
        id: p.id,
        title: p.title,
        sourceUrl: p.sourceUrl,
        thumbnail: p.thumbnail,
        entryCount: p.entryCount,
        queuedCount: p.items.filter((i) => i.downloadId).length,
        updatedAt: p.updatedAt,
      }));
    case "download_playlist":
      return downloadPlaylist(args.request as PlaylistDownloadRequest);
    case "get_playlist_defaults":
      return playlistDefaults;
    case "update_playlist_defaults":
      playlistDefaults = args.defaults as PlaylistDefaults;
      return playlistDefaults;
    case "list_library":
      return listLibrary(args.query ?? {});
    case "set_library_category": {
      const item = library.find((i) => i.id === args.id);
      if (!item) fail("NOT_FOUND", `download ${String(args.id)} does not exist`);
      const category = args.category as LibraryItem["category"] | null;
      Object.assign(item, {
        category: category ?? item.category,
        categoryOverridden: category !== null,
      });
      return item;
    }
    case "rescan_library":
      return 0;
    case "get_library_settings":
      return librarySettings;
    case "update_library_settings":
      librarySettings = args.settings as LibrarySettings;
      return librarySettings;
    case "get_automation_settings":
      return automationSettings;
    case "update_automation_settings":
      automationSettings = args.settings as AutomationSettings;
      return automationSettings;
    case "automation_status":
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
      };
    case "list_rules":
      return rules;
    case "save_rule": {
      const rule = args.rule as DownloadRule;
      if (
        !rule.actions.folder &&
        !rule.actions.skipIfExists &&
        rule.actions.speedLimitBps === undefined &&
        !rule.actions.priority
      ) {
        fail("VALIDATION", `rule “${rule.name}” doesn't do anything`);
      }
      ruleSeq += 1;
      const saved = { ...rule, id: rule.id || `rule-${String(ruleSeq)}` };
      rules = rules.some((x) => x.id === saved.id)
        ? rules.map((x) => (x.id === saved.id ? saved : x))
        : [...rules, saved];
      return saved;
    }
    case "delete_rule":
      rules = rules.filter((x) => x.id !== args.id);
      return null;
    case "reorder_rules": {
      const ids = args.ids as string[];
      rules = ids
        .map((id) => rules.find((x) => x.id === id))
        .filter((x): x is DownloadRule => x !== undefined);
      return rules;
    }
    case "list_schedules":
      return schedules;
    case "save_schedule": {
      const schedule = args.schedule as BandwidthSchedule;
      const saved = { ...schedule, id: schedule.id || `schedule-${String(schedules.length + 1)}` };
      schedules = [...schedules.filter((x) => x.id !== saved.id), saved];
      return saved;
    }
    case "delete_schedule":
      schedules = schedules.filter((x) => x.id !== args.id);
      return null;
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

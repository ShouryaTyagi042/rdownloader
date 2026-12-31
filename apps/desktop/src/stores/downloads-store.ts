import type {
  AddDownloadRequest,
  DownloadTask,
  EngineHealth,
  EngineSettings,
  GlobalStats,
  SlowMode,
} from "@rdownloader/shared";
import { create } from "zustand";

import {
  EMPTY_COLLECTION,
  applyProgress,
  fromList,
  remove,
  upsert,
  type DownloadAction,
  type DownloadCollection,
} from "@/features/downloads/model";
import {
  addDownload,
  cancelDownload,
  getEngineHealth,
  getEngineSettings,
  getSlowMode,
  listDownloads,
  moveDownload,
  openDownload,
  openSourcePage,
  pauseAll,
  pauseDownload,
  removeDownload,
  resumeAll,
  resumeDownload,
  retryDownload,
  revealDownload,
  setSlowMode,
  toIpcError,
} from "@/lib/ipc/commands";
import { onEngineHealth, onProgress, onRemoved, onTaskChanged } from "@/lib/ipc/events";

type LoadState = { status: "idle" | "loading" | "ready" } | { status: "error"; message: string };

interface DownloadsState {
  downloads: DownloadCollection;
  stats: GlobalStats | null;
  health: EngineHealth | null;
  /** Used for the queue summary; kept current by the Settings screen. */
  engineSettings: EngineSettings | null;
  slowMode: SlowMode | null;
  load: LoadState;
  /** Loads downloads and subscribes to backend events. Safe to call repeatedly. */
  init: () => Promise<void>;
  add: (request: AddDownloadRequest) => Promise<DownloadTask>;
  run: (action: DownloadAction, id: string) => Promise<void>;
  pauseAll: () => Promise<number>;
  resumeAll: () => Promise<number>;
  setEngineSettings: (settings: EngineSettings) => void;
  setSlowMode: (slowMode: SlowMode) => Promise<void>;
}

/** Actions whose backend call returns the updated download. */
const TASK_ACTIONS = {
  pause: pauseDownload,
  resume: resumeDownload,
  cancel: cancelDownload,
  retry: retryDownload,
  moveTop: (id: string) => moveDownload(id, "front"),
  moveBottom: (id: string) => moveDownload(id, "back"),
} satisfies Partial<Record<DownloadAction, (id: string) => Promise<DownloadTask>>>;

let subscribed = false;

export const useDownloadsStore = create<DownloadsState>()((set, get) => ({
  downloads: EMPTY_COLLECTION,
  stats: null,
  health: null,
  engineSettings: null,
  slowMode: null,
  load: { status: "idle" },

  init: async () => {
    if (get().load.status === "loading" || get().load.status === "ready") return;
    set({ load: { status: "loading" } });

    if (!subscribed) {
      subscribed = true;
      await Promise.all([
        onTaskChanged((task) => {
          set((s) => ({ downloads: upsert(s.downloads, task) }));
        }),
        onProgress(({ updates, stats }) => {
          set((s) => ({ downloads: applyProgress(s.downloads, updates), stats }));
        }),
        onEngineHealth((health) => {
          set({ health });
        }),
        onRemoved((id) => {
          set((s) => ({ downloads: remove(s.downloads, id) }));
        }),
      ]);
    }

    try {
      const [tasks, health, engineSettings, slowMode] = await Promise.all([
        listDownloads(),
        getEngineHealth(),
        getEngineSettings(),
        getSlowMode(),
      ]);
      set({
        downloads: fromList(tasks),
        health,
        engineSettings,
        slowMode,
        load: { status: "ready" },
      });
    } catch (error) {
      set({ load: { status: "error", message: toIpcError(error).message } });
    }
  },

  add: async (request) => {
    const task = await addDownload(request);
    set((s) => ({ downloads: upsert(s.downloads, task) }));
    return task;
  },

  run: async (action, id) => {
    switch (action) {
      case "open":
        await openDownload(id);
        return;
      case "reveal":
        await revealDownload(id);
        return;
      case "openPage":
        await openSourcePage(id);
        return;
      case "remove":
        await removeDownload(id);
        set((s) => ({ downloads: remove(s.downloads, id) }));
        return;
      default: {
        const task = await TASK_ACTIONS[action](id);
        set((s) => ({ downloads: upsert(s.downloads, task) }));
      }
    }
  },

  // Per-download updates arrive as `downloads://task` events.
  pauseAll: () => pauseAll(),
  resumeAll: () => resumeAll(),
  setEngineSettings: (engineSettings) => {
    set({ engineSettings });
  },
  setSlowMode: async (slowMode) => {
    set({ slowMode: await setSlowMode(slowMode) });
  },
}));

/** Test helper: resets the store and subscription flag. */
export function resetDownloadsStore(): void {
  subscribed = false;
  useDownloadsStore.setState({
    downloads: EMPTY_COLLECTION,
    stats: null,
    health: null,
    engineSettings: null,
    slowMode: null,
    load: { status: "idle" },
  });
}

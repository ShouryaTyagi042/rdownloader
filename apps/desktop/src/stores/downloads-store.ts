import type {
  AddDownloadRequest,
  DownloadTask,
  EngineHealth,
  GlobalStats,
} from "@rdownloader/shared";
import { create } from "zustand";

import {
  EMPTY_COLLECTION,
  applyProgress,
  fromList,
  upsert,
  type DownloadAction,
  type DownloadCollection,
} from "@/features/downloads/model";
import {
  addDownload,
  cancelDownload,
  getEngineHealth,
  listDownloads,
  pauseDownload,
  resumeDownload,
  retryDownload,
  toIpcError,
} from "@/lib/ipc/commands";
import { onEngineHealth, onProgress, onTaskChanged } from "@/lib/ipc/events";

type LoadState = { status: "idle" | "loading" | "ready" } | { status: "error"; message: string };

interface DownloadsState {
  downloads: DownloadCollection;
  stats: GlobalStats | null;
  health: EngineHealth | null;
  load: LoadState;
  /** Loads downloads and subscribes to backend events. Safe to call repeatedly. */
  init: () => Promise<void>;
  add: (request: AddDownloadRequest) => Promise<DownloadTask>;
  run: (action: DownloadAction, id: string) => Promise<void>;
}

const ACTIONS: Record<DownloadAction, (id: string) => Promise<DownloadTask>> = {
  pause: pauseDownload,
  resume: resumeDownload,
  cancel: cancelDownload,
  retry: retryDownload,
};

let subscribed = false;

export const useDownloadsStore = create<DownloadsState>()((set, get) => ({
  downloads: EMPTY_COLLECTION,
  stats: null,
  health: null,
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
      ]);
    }

    try {
      const [tasks, health] = await Promise.all([listDownloads(), getEngineHealth()]);
      set({ downloads: fromList(tasks), health, load: { status: "ready" } });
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
    const task = await ACTIONS[action](id);
    set((s) => ({ downloads: upsert(s.downloads, task) }));
  },
}));

/** Test helper: resets the store and subscription flag. */
export function resetDownloadsStore(): void {
  subscribed = false;
  useDownloadsStore.setState({
    downloads: EMPTY_COLLECTION,
    stats: null,
    health: null,
    load: { status: "idle" },
  });
}

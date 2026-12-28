import type {
  IpcError,
  PlaylistDefaults,
  PlaylistDownloadResult,
  PlaylistSummary,
  PlaylistView,
  QualityProfile,
} from "@rdownloader/shared";
import { create } from "zustand";

import {
  downloadPlaylist,
  getPlaylist,
  getPlaylistDefaults,
  importPlaylist,
  listPlaylists,
  toIpcError,
  updatePlaylistDefaults,
} from "@/lib/ipc/commands";

export type PlaylistLoad =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "ready"; view: PlaylistView }
  | { status: "error"; error: IpcError };

/** Batch options for the open playlist (seeded from the saved defaults). */
export interface BatchOptions {
  profile: QualityProfile;
  nameTemplate: string;
  subfolder: boolean;
  skipExisting: boolean;
}

export const FALLBACK_DEFAULTS: PlaylistDefaults = {
  profile: "best",
  nameTemplate: "{index} - {title}",
  subfolder: true,
  skipExisting: true,
  subtitles: [],
};

interface PlaylistState {
  load: PlaylistLoad;
  selected: ReadonlySet<string>;
  options: BatchOptions;
  defaults: PlaylistDefaults | null;
  recent: PlaylistSummary[];
  submitting: boolean;
  result: PlaylistDownloadResult | null;
  submitError: string | null;
  /** Imports (or refreshes) a playlist URL. */
  importUrl: (url: string, refresh?: boolean) => Promise<void>;
  /** Opens a stored playlist. */
  open: (id: string) => Promise<void>;
  close: () => void;
  toggle: (entryId: string) => void;
  selectAll: () => void;
  selectNone: () => void;
  setOptions: (patch: Partial<BatchOptions>) => void;
  download: (scope: "selected" | "all") => Promise<void>;
  loadRecent: () => Promise<void>;
  loadDefaults: () => Promise<void>;
  saveDefaults: (defaults: PlaylistDefaults) => Promise<void>;
}

function optionsFrom(d: PlaylistDefaults): BatchOptions {
  return {
    profile: d.profile,
    nameTemplate: d.nameTemplate,
    subfolder: d.subfolder,
    skipExisting: d.skipExisting,
  };
}

/** Ignores answers to superseded loads. */
let loadSeq = 0;

export const usePlaylistStore = create<PlaylistState>()((set, get) => {
  async function show(fetchView: () => Promise<PlaylistView>) {
    loadSeq += 1;
    const seq = loadSeq;
    set({ load: { status: "loading" }, result: null, submitError: null });
    if (!get().defaults) await get().loadDefaults();
    try {
      const view = await fetchView();
      if (seq !== loadSeq) return;
      set({
        load: { status: "ready", view },
        selected: new Set(view.items.filter((i) => i.selected).map((i) => i.entryId)),
        options: optionsFrom(get().defaults ?? FALLBACK_DEFAULTS),
      });
    } catch (error) {
      if (seq === loadSeq) set({ load: { status: "error", error: toIpcError(error) } });
    }
  }

  return {
    load: { status: "idle" },
    selected: new Set(),
    options: optionsFrom(FALLBACK_DEFAULTS),
    defaults: null,
    recent: [],
    submitting: false,
    result: null,
    submitError: null,

    importUrl: (url, refresh = false) => show(() => importPlaylist(url, refresh)),
    open: (id) => show(() => getPlaylist(id)),
    close: () => {
      loadSeq += 1;
      set({ load: { status: "idle" }, result: null, submitError: null });
    },

    toggle: (entryId) => {
      const next = new Set(get().selected);
      if (next.has(entryId)) next.delete(entryId);
      else next.add(entryId);
      set({ selected: next, result: null });
    },
    selectAll: () => {
      const { load } = get();
      if (load.status !== "ready") return;
      set({ selected: new Set(load.view.items.map((i) => i.entryId)), result: null });
    },
    selectNone: () => {
      set({ selected: new Set(), result: null });
    },
    setOptions: (patch) => {
      set((s) => ({ options: { ...s.options, ...patch }, result: null }));
    },

    download: async (scope) => {
      const { load, selected, options } = get();
      if (load.status !== "ready") return;
      const { view } = load;
      const entryIds =
        scope === "all"
          ? view.items.map((i) => i.entryId)
          : view.items.filter((i) => selected.has(i.entryId)).map((i) => i.entryId);
      if (entryIds.length === 0) return;
      set({ submitting: true, submitError: null, result: null });
      try {
        const result = await downloadPlaylist({
          playlistId: view.id,
          entryIds,
          profile: options.profile,
          nameTemplate: options.nameTemplate,
          subfolder: options.subfolder,
          skipExisting: options.skipExisting,
        });
        // Reload for the new download links and skip reasons.
        const fresh = await getPlaylist(view.id);
        set((s) => ({
          result,
          load:
            s.load.status === "ready" && s.load.view.id === view.id
              ? { status: "ready", view: fresh }
              : s.load,
          selected: scope === "all" ? new Set(entryIds) : s.selected,
        }));
        void get().loadRecent();
      } catch (error) {
        set({ submitError: toIpcError(error).message });
      } finally {
        set({ submitting: false });
      }
    },

    loadRecent: async () => {
      try {
        set({ recent: await listPlaylists() });
      } catch {
        set({ recent: [] });
      }
    },
    loadDefaults: async () => {
      try {
        set({ defaults: await getPlaylistDefaults() });
      } catch {
        set({ defaults: FALLBACK_DEFAULTS });
      }
    },
    saveDefaults: async (defaults) => {
      const saved = await updatePlaylistDefaults(defaults);
      set({ defaults: saved });
    },
  };
});

export function resetPlaylistStore(): void {
  loadSeq = 0;
  usePlaylistStore.setState({
    load: { status: "idle" },
    selected: new Set(),
    options: optionsFrom(FALLBACK_DEFAULTS),
    defaults: null,
    recent: [],
    submitting: false,
    result: null,
    submitError: null,
  });
}

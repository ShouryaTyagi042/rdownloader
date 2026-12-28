import type { Category, IpcError, LibraryPage, LibrarySort } from "@rdownloader/shared";
import { create } from "zustand";

import type { LibraryFilter } from "@/features/library/library-model";
import {
  listLibrary,
  openDownload,
  rescanLibrary,
  revealDownload,
  setLibraryCategory,
  toIpcError,
} from "@/lib/ipc/commands";
import { onLibraryChanged } from "@/lib/ipc/events";

interface LibraryState {
  filter: LibraryFilter;
  search: string;
  sort: LibrarySort;
  page: LibraryPage | null;
  loading: boolean;
  error: IpcError | null;
  /** Last open/reveal/category failure. */
  actionError: string | null;
  init: () => Promise<void>;
  load: () => Promise<void>;
  setFilter: (filter: LibraryFilter) => void;
  setSearch: (search: string) => void;
  setSort: (sort: LibrarySort) => void;
  setCategory: (id: string, category: Category | null) => Promise<void>;
  open: (id: string) => Promise<void>;
  reveal: (id: string) => Promise<void>;
  rescan: () => Promise<void>;
}

const RELOAD_DELAY_MS = 250;

let subscribed = false;
let loadSeq = 0;
let reloadTimer: ReturnType<typeof setTimeout> | undefined;

export const useLibraryStore = create<LibraryState>()((set, get) => {
  /** Coalesces bursts of backend changes into one reload. */
  function scheduleReload(delay = RELOAD_DELAY_MS) {
    clearTimeout(reloadTimer);
    reloadTimer = setTimeout(() => void get().load(), delay);
  }

  async function act(run: () => Promise<unknown>) {
    set({ actionError: null });
    try {
      await run();
    } catch (error) {
      set({ actionError: toIpcError(error).message });
    }
  }

  return {
    filter: "all",
    search: "",
    sort: "recent",
    page: null,
    loading: false,
    error: null,
    actionError: null,

    init: async () => {
      if (!subscribed) {
        subscribed = true;
        await onLibraryChanged(() => {
          scheduleReload();
        });
      }
      await get().load();
    },

    load: async () => {
      loadSeq += 1;
      const seq = loadSeq;
      const { filter, search, sort } = get();
      set({ loading: true });
      try {
        const page = await listLibrary({
          ...(search.trim() ? { search: search.trim() } : {}),
          ...(filter === "duplicates" ? { duplicatesOnly: true } : {}),
          ...(filter !== "all" && filter !== "duplicates" ? { category: filter } : {}),
          sort,
        });
        if (seq === loadSeq) set({ page, error: null });
      } catch (error) {
        if (seq === loadSeq) set({ error: toIpcError(error) });
      } finally {
        if (seq === loadSeq) set({ loading: false });
      }
    },

    setFilter: (filter) => {
      set({ filter });
      void get().load();
    },
    setSearch: (search) => {
      set({ search });
      scheduleReload(200);
    },
    setSort: (sort) => {
      set({ sort });
      void get().load();
    },

    setCategory: (id, category) =>
      act(async () => {
        await setLibraryCategory(id, category);
        await get().load();
      }),
    open: (id) => act(() => openDownload(id)),
    reveal: (id) => act(() => revealDownload(id)),
    rescan: () =>
      act(async () => {
        await rescanLibrary();
        await get().load();
      }),
  };
});

export function resetLibraryStore(): void {
  subscribed = false;
  loadSeq = 0;
  clearTimeout(reloadTimer);
  useLibraryStore.setState({
    filter: "all",
    search: "",
    sort: "recent",
    page: null,
    loading: false,
    error: null,
    actionError: null,
  });
}

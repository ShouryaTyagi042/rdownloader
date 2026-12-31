import type {
  AudioFormat,
  EngineHealth,
  IpcError,
  MediaExtractionResult,
} from "@rdownloader/shared";
import { create } from "zustand";

import { audioSelection, mediaInfo, qualityOptions } from "@/features/capture/capture-model";
import { extractMedia, getMediaHealth, toIpcError } from "@/lib/ipc/commands";
import { onCaptureRequest } from "@/lib/ipc/events";

import { useDownloadsStore } from "./downloads-store";
import { useNavigationStore } from "./navigation-store";
import { usePlaylistStore } from "./playlist-store";

export type Extraction =
  | { status: "idle" }
  | { status: "loading"; url: string }
  | { status: "ready"; url: string; result: MediaExtractionResult }
  | { status: "error"; url: string; error: IpcError };

export type CaptureMode = "video" | "audio";
export type AddMode = "queue" | "paused";

interface CaptureState {
  extraction: Extraction;
  health: EngineHealth | null;
  mode: CaptureMode;
  quality: string;
  audio: AudioFormat;
  subtitles: string[];
  submitting: boolean;
  submitError: string | null;
  /** The link is already downloaded or in progress; offer "download anyway". */
  duplicate: boolean;
  /** Title of the last download added from this screen. */
  added: string | null;
  /** Page the link was found on, when the browser extension sent it. */
  pageUrl: string | null;
  init: () => Promise<void>;
  fetch: (url: string, pageUrl?: string) => Promise<void>;
  setMode: (mode: CaptureMode) => void;
  setQuality: (key: string) => void;
  setAudio: (format: AudioFormat) => void;
  toggleSubtitle: (language: string) => void;
  download: (mode: AddMode, allowDuplicate?: boolean) => Promise<void>;
}

const INITIAL = {
  mode: "video" as CaptureMode,
  quality: "best",
  audio: "original" as AudioFormat,
  subtitles: [] as string[],
  submitting: false,
  submitError: null,
  duplicate: false,
  added: null,
  pageUrl: null as string | null,
};

let subscribed = false;
/** Ignores answers to superseded fetches. */
let fetchSeq = 0;

export const useCaptureStore = create<CaptureState>()((set, get) => ({
  extraction: { status: "idle" },
  health: null,
  ...INITIAL,

  init: async () => {
    if (!subscribed) {
      subscribed = true;
      // Links sent from the browser extension open here.
      await onCaptureRequest(({ url, pageUrl }) => {
        useNavigationStore.getState().setView("capture");
        void get().fetch(url, pageUrl);
      });
    }
    try {
      set({ health: await getMediaHealth() });
    } catch {
      set({ health: null });
    }
  },

  fetch: async (raw, pageUrl) => {
    const url = raw.trim();
    if (!url) return;
    fetchSeq += 1;
    const seq = fetchSeq;
    set({ extraction: { status: "loading", url }, ...INITIAL, pageUrl: pageUrl ?? null });
    usePlaylistStore.getState().close();
    try {
      const result = await extractMedia(url);
      if (seq !== fetchSeq) return;
      set({ extraction: { status: "ready", url, result } });
      // Playlists open in the batch view (reusing this extraction).
      if (result.playlist) void usePlaylistStore.getState().importUrl(url);
    } catch (error) {
      if (seq === fetchSeq) set({ extraction: { status: "error", url, error: toIpcError(error) } });
    }
  },

  setMode: (mode) => {
    set({ mode, submitError: null, added: null });
  },
  setQuality: (quality) => {
    set({ quality, added: null });
  },
  setAudio: (audio) => {
    set({ audio, added: null });
  },
  toggleSubtitle: (language) => {
    const subs = get().subtitles;
    set({
      subtitles: subs.includes(language) ? subs.filter((s) => s !== language) : [...subs, language],
      added: null,
    });
  },

  download: async (mode, allowDuplicate = false) => {
    const { extraction, quality, audio, subtitles, pageUrl } = get();
    if (extraction.status !== "ready") return;
    const { result } = extraction;
    const option = qualityOptions(result).find((o) => o.key === quality);
    const selection =
      get().mode === "audio"
        ? audioSelection(audio, subtitles)
        : { ...(option?.selection ?? { format: "bv*+ba/b" }), subtitles: [...subtitles] };
    set({ submitting: true, submitError: null, duplicate: false, added: null });
    try {
      await useDownloadsStore.getState().add({
        url: result.webpageUrl || extraction.url,
        media: selection,
        mediaInfo: mediaInfo(result, get().mode === "video" ? option : undefined),
        ...(mode === "paused" ? { startPaused: true } : { queuePosition: "back" as const }),
        ...(pageUrl ? { pageUrl } : {}),
        ...(allowDuplicate ? { allowDuplicate: true } : {}),
      });
      set({ added: result.title });
    } catch (error) {
      const err = toIpcError(error);
      set({ submitError: err.message, duplicate: err.code === "DUPLICATE" });
    } finally {
      set({ submitting: false });
    }
  },
}));

export function resetCaptureStore(): void {
  subscribed = false;
  fetchSeq = 0;
  useCaptureStore.setState({ extraction: { status: "idle" }, health: null, ...INITIAL });
}

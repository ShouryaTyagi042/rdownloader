/**
 * Turns an extraction result into choices a person can make: one option per
 * video resolution (paired with the best audio), audio-only conversions, and
 * subtitles. Pure functions; the screen only renders them.
 */
import type {
  AudioFormat,
  MediaExtractionResult,
  MediaFormat,
  MediaInfo,
  MediaSelection,
  SubtitleTrack,
} from "@rdownloader/shared";

import { formatBytes } from "@/lib/format";

export interface QualityOption {
  key: string;
  label: string;
  detail: string;
  selection: MediaSelection;
  info: Pick<MediaInfo, "width" | "height" | "vcodec" | "acodec">;
}

export interface AudioOption {
  key: AudioFormat;
  label: string;
  detail: string;
}

/** Shortens codec ids: `avc1.640028` → `H.264`. */
export function codecName(codec: string | null): string | null {
  if (!codec) return null;
  const c = codec.toLowerCase();
  if (c.startsWith("avc") || c.startsWith("h264")) return "H.264";
  if (c.startsWith("hev") || c.startsWith("hvc") || c.startsWith("h265")) return "H.265";
  if (c.startsWith("vp09") || c === "vp9") return "VP9";
  if (c.startsWith("av01")) return "AV1";
  if (c.startsWith("mp4a")) return "AAC";
  if (c.startsWith("opus")) return "Opus";
  return codec.split(".")[0] ?? codec;
}

function bestBy<T>(items: readonly T[], score: (t: T) => number): T | undefined {
  let best: T | undefined;
  for (const item of items) if (best === undefined || score(item) > score(best)) best = item;
  return best;
}

export function bestAudio(formats: readonly MediaFormat[]): MediaFormat | undefined {
  return bestBy(
    formats.filter((f) => f.kind === "audioOnly"),
    (f) => f.tbr ?? 0,
  );
}

function sizeText(bytes: number | null, estimate: boolean): string | null {
  if (bytes === null) return null;
  return `${estimate ? "~" : ""}${formatBytes(bytes)}`;
}

/** "Best available" first, then one option per resolution, tallest first. */
export function qualityOptions(result: MediaExtractionResult): QualityOption[] {
  const formats = result.formats;
  const audio = bestAudio(formats);
  const video = formats.filter((f) => f.kind !== "audioOnly");
  const options: QualityOption[] = [
    {
      key: "best",
      label: "Best available",
      detail: "Highest quality video with the best audio",
      selection: { format: "bv*+ba/b", subtitles: [] },
      info: {},
    },
  ];
  const heights = [
    ...new Set(video.map((f) => f.height).filter((h): h is number => h !== null)),
  ].sort((a, b) => b - a);
  for (const height of heights) {
    // Prefer a single file with audio when it's as good, else the best video-only stream.
    const atHeight = video.filter((f) => f.height === height);
    const pick = bestBy(atHeight, (f) => (f.tbr ?? 0) + (f.kind === "muxed" ? 0.5 : 0));
    if (!pick) continue;
    const needsAudio = pick.kind === "videoOnly";
    const format = needsAudio
      ? audio
        ? `${pick.id}+${audio.id}`
        : `${pick.id}+ba/${pick.id}`
      : pick.id;
    const total =
      pick.filesize !== null && (!needsAudio || audio?.filesize != null)
        ? pick.filesize + (needsAudio ? (audio?.filesize ?? 0) : 0)
        : null;
    const estimate = pick.filesizeIsEstimate || (needsAudio && (audio?.filesizeIsEstimate ?? true));
    const parts = [
      pick.ext,
      codecName(pick.vcodec),
      pick.fps && pick.fps > 30 ? `${String(Math.round(pick.fps))} fps` : null,
      sizeText(total, estimate),
    ].filter(Boolean);
    options.push({
      key: `h${String(height)}`,
      label: `${String(height)}p`,
      detail: parts.join(" · "),
      selection: { format, subtitles: [] },
      info: {
        ...(pick.width !== null ? { width: pick.width } : {}),
        height,
        ...(pick.vcodec ? { vcodec: pick.vcodec } : {}),
        ...((needsAudio ? audio?.acodec : pick.acodec)
          ? { acodec: (needsAudio ? audio?.acodec : pick.acodec) ?? "" }
          : {}),
      },
    });
  }
  // Direct files and some sites report no resolution at all.
  if (heights.length === 0) {
    for (const f of video) {
      options.push({
        key: `f${f.id}`,
        label: f.note ?? f.ext.toUpperCase(),
        detail: [f.ext, sizeText(f.filesize, f.filesizeIsEstimate)].filter(Boolean).join(" · "),
        selection: { format: f.id, subtitles: [] },
        info: {},
      });
    }
  }
  return options;
}

export const AUDIO_OPTIONS: readonly AudioOption[] = [
  { key: "original", label: "Original", detail: "Best audio stream, no re-encoding" },
  { key: "mp3", label: "MP3", detail: "Plays everywhere" },
  { key: "m4a", label: "M4A (AAC)", detail: "Smaller, Apple-friendly" },
  { key: "opus", label: "Opus", detail: "Efficient, modern" },
  { key: "flac", label: "FLAC", detail: "Lossless container" },
  { key: "wav", label: "WAV", detail: "Uncompressed" },
];

/** Whether an audio-only download is possible. */
export function hasAudio(result: MediaExtractionResult): boolean {
  return result.formats.some((f) => f.kind !== "videoOnly");
}

export function audioSelection(format: AudioFormat, subtitles: readonly string[]): MediaSelection {
  return { format: "ba/b", audioFormat: format, subtitles: [...subtitles] };
}

export function splitSubtitles(tracks: readonly SubtitleTrack[]): {
  uploaded: SubtitleTrack[];
  automatic: SubtitleTrack[];
} {
  return {
    uploaded: tracks.filter((t) => !t.automatic),
    automatic: tracks.filter((t) => t.automatic),
  };
}

/** Display metadata stored with the download. */
export function mediaInfo(result: MediaExtractionResult, option?: QualityOption): MediaInfo {
  return {
    title: result.title,
    ...(result.thumbnail ? { thumbnail: result.thumbnail } : {}),
    ...(result.duration !== null ? { duration: result.duration } : {}),
    extractor: result.extractor,
    ...(option?.info ?? {}),
  };
}

/** What each extraction failure means, in words. */
export const REASON_HINT: Record<string, string> = {
  unsupported: "Try the page's direct media link, or paste a link from a supported site.",
  loginRequired: "RDownloader only downloads media you can watch without signing in.",
  geoRestricted: "The site limits this media to certain countries.",
  drm: "Protected (DRM) media can't be downloaded. This is intentional.",
  live: "Wait until the stream ends and the recording is published.",
  network: "Check your internet connection, then try again.",
  extractorOutdated: "Update yt-dlp (brew upgrade yt-dlp) and try again.",
  unavailable: "The media may be private, removed or not published yet.",
  timeout: "The site was slow to respond. Try again in a moment.",
  toolMissing: "Install yt-dlp with `brew install yt-dlp`, then restart RDownloader.",
};

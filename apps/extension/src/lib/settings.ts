/** User settings for detection. Stored in chrome.storage.local. Pure helpers. */
import { z } from "zod";

import type { DetectedMedia } from "./detect";

export const MIN_VIDEO_MB_LIMIT = { min: 1, max: 100_000 } as const;
const MB = 1024 * 1024;

/** Preferred video quality: a height, or the best one offered. */
export const QUALITIES = [240, 360, 480, 720, 1080, 1440, 2160, "best"] as const;
export type Quality = (typeof QUALITIES)[number];

export const settingsSchema = z.strictObject({
  /** Show only videos at least `minVideoMB` in size (plus video streams). */
  videoOnly: z.boolean(),
  minVideoMB: z.number().int().min(MIN_VIDEO_MB_LIMIT.min).max(MIN_VIDEO_MB_LIMIT.max),
  /** Quality chosen for a video offered in several. */
  quality: z.literal(QUALITIES),
  /** Save batches from all tabs in a new subfolder. */
  subfolder: z.boolean(),
});
export type Settings = z.infer<typeof settingsSchema>;

export const DEFAULT_SETTINGS: Settings = {
  videoOnly: false,
  minVideoMB: 50,
  quality: 360,
  subfolder: false,
};

/** Reads stored settings, falling back to defaults for anything invalid. */
export function parseSettings(raw: unknown): Settings {
  const merged = { ...DEFAULT_SETTINGS, ...(typeof raw === "object" && raw ? raw : {}) };
  const parsed = settingsSchema.safeParse(merged);
  return parsed.success ? parsed.data : DEFAULT_SETTINGS;
}

/**
 * Whether an item is shown under the current settings. With the video filter
 * on, a video file must have a known size at or above the minimum; streams
 * (HLS/DASH) have no single size and are kept so they can be opened in the app.
 */
export function passes(m: DetectedMedia, settings: Settings): boolean {
  if (!settings.videoOnly) return true;
  if (m.kind === "stream") return true;
  return m.kind === "video" && m.sizeBytes !== null && m.sizeBytes >= settings.minVideoMB * MB;
}

/**
 * Whether a video is shown. One quality that is big enough keeps them all, so
 * the size filter doesn't hide the smaller file the user prefers to download.
 */
export function groupPasses(group: { variants: DetectedMedia[] }, settings: Settings): boolean {
  return group.variants.some((m) => passes(m, settings));
}

/** Whether a size lookup could change the item's visibility. */
export function needsSize(m: DetectedMedia, settings: Settings): boolean {
  return settings.videoOnly && m.kind === "video" && m.sizeBytes === null;
}

/** A default subfolder name for a batch from all tabs, e.g. "Tabs 2026-12-29 14.05". */
export function defaultBatchFolder(now: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `Tabs ${String(now.getFullYear())}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}.${pad(now.getMinutes())}`;
}

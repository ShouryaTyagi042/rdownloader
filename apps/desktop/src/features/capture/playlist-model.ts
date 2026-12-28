/**
 * Playlist view logic: per-entry status (from the linked download), overall
 * progress, template checks and a file-name preview that mirrors the Rust
 * renderer (`rdownloader_core::playlist`).
 */
import type {
  DownloadTask,
  PlaylistDownloadResult,
  PlaylistItemView,
  QualityProfile,
  SkipReason,
} from "@rdownloader/shared";

import type { DownloadCollection } from "@/features/downloads/model";

export type EntryStatus =
  | { kind: "new" }
  | { kind: "skipped"; reason: SkipReason }
  | { kind: "queued" }
  | { kind: "active"; label: string; percent: number | undefined }
  | { kind: "paused" }
  | { kind: "completed" }
  | { kind: "failed"; message: string }
  | { kind: "cancelled" };

export function entryStatus(item: PlaylistItemView, downloads: DownloadCollection): EntryStatus {
  const task: DownloadTask | undefined = item.downloadId
    ? downloads.byId[item.downloadId]
    : undefined;
  if (!task)
    return item.skipReason ? { kind: "skipped", reason: item.skipReason } : { kind: "new" };
  switch (task.status) {
    case "queued":
      return { kind: "queued" };
    case "extracting":
      return { kind: "active", label: "Preparing", percent: undefined };
    case "downloading":
      return {
        kind: "active",
        label: "Downloading",
        percent: task.totalBytes
          ? Math.round((task.downloadedBytes / task.totalBytes) * 100)
          : undefined,
      };
    case "processing":
      return { kind: "active", label: "Processing", percent: undefined };
    case "paused":
      return { kind: "paused" };
    case "completed":
      return { kind: "completed" };
    case "failed":
      return { kind: "failed", message: task.error.message };
    case "cancelled":
      return { kind: "cancelled" };
  }
}

export interface PlaylistProgress {
  total: number;
  /** Entries with a download (any state). */
  started: number;
  completed: number;
  active: number;
  failed: number;
  skipped: number;
}

export function playlistProgress(
  items: readonly PlaylistItemView[],
  downloads: DownloadCollection,
): PlaylistProgress {
  const p: PlaylistProgress = {
    total: items.length,
    started: 0,
    completed: 0,
    active: 0,
    failed: 0,
    skipped: 0,
  };
  for (const item of items) {
    const s = entryStatus(item, downloads);
    if (s.kind === "skipped") p.skipped += 1;
    if (item.downloadId && downloads.byId[item.downloadId]) p.started += 1;
    if (s.kind === "completed") p.completed += 1;
    if (s.kind === "active" || s.kind === "queued") p.active += 1;
    if (s.kind === "failed") p.failed += 1;
  }
  return p;
}

export const PROFILES: readonly { key: QualityProfile; label: string }[] = [
  { key: "best", label: "Best available" },
  { key: "max2160", label: "Up to 4K (2160p)" },
  { key: "max1080", label: "Up to 1080p" },
  { key: "max720", label: "Up to 720p" },
  { key: "max480", label: "Up to 480p" },
  { key: "audioOriginal", label: "Audio only (original)" },
  { key: "audioMp3", label: "Audio only (MP3)" },
  { key: "audioM4a", label: "Audio only (M4A)" },
];

export const TEMPLATE_PRESETS: readonly { template: string; label: string }[] = [
  { template: "{index} - {title}", label: "Numbered (01 - Title)" },
  { template: "{title}", label: "Title only" },
  { template: "{title} [{id}]", label: "Title [id]" },
  { template: "{playlist} - {index} - {title}", label: "Playlist - 01 - Title" },
];

const PLACEHOLDERS = ["index", "title", "id", "playlist"];

/** Same rules as the backend; returns a message, or `null` when valid. */
export function templateError(template: string): string | null {
  if (template.trim() === "" || template.length > 200) return "Use 1–200 characters.";
  // eslint-disable-next-line no-control-regex -- rejecting control characters is the point
  if (/[/\\]|\.\.|[\u0000-\u001f]/.test(template)) return "No folders, “..” or control characters.";
  const names = [...template.matchAll(/\{([^}]*)\}/g)].map((m) => m[1] ?? "");
  if (
    template.replace(/\{[^}]*\}/g, "").includes("{") ||
    template.replace(/\{[^}]*\}/g, "").includes("}")
  ) {
    return "Unmatched { or }.";
  }
  const unknown = names.find((n) => !PLACEHOLDERS.includes(n));
  if (unknown !== undefined)
    return `Unknown placeholder {${unknown}}. Use {index}, {title}, {id} or {playlist}.`;
  if (!names.some((n) => n === "index" || n === "title" || n === "id")) {
    return "Include {index}, {title} or {id} so each file gets its own name.";
  }
  return null;
}

/** Mirrors `sanitize_component` in Rust. */
export function sanitize(text: string): string {
  const replaced = text
    .replace(/[/\\:*?"<>|]/g, "_")
    // eslint-disable-next-line no-control-regex -- see Rust counterpart
    .replace(/[\u0000-\u001f]/g, " ");
  return replaced
    .split(/\s+/)
    .filter(Boolean)
    .join(" ")
    .replace(/^[.\s]+|[.\s]+$/g, "")
    .slice(0, 180)
    .trimEnd();
}

export function previewName(
  template: string,
  item: Pick<PlaylistItemView, "position" | "title" | "entryId">,
  total: number,
  playlist: string,
): string {
  const width = Math.max(String(total).length, 2);
  const out = template
    .replaceAll("{index}", String(item.position).padStart(width, "0"))
    .replaceAll("{title}", sanitize(item.title ?? item.entryId))
    .replaceAll("{id}", sanitize(item.entryId))
    .replaceAll("{playlist}", sanitize(playlist));
  return sanitize(out) || String(item.position).padStart(width, "0");
}

const REASON_TEXT: Record<SkipReason, string> = {
  alreadyDownloaded: "already downloaded",
  inProgress: "already in progress",
  duplicate: "downloaded elsewhere",
};

export function skipText(reason: SkipReason): string {
  return REASON_TEXT[reason];
}

/** "Queued 7 · skipped 2 (already downloaded) · 1 failed". */
export function resultSummary(result: PlaylistDownloadResult): string {
  const parts = [`Queued ${String(result.queued.length)}`];
  if (result.skipped.length > 0) {
    const reasons = [...new Set(result.skipped.map((s) => skipText(s.reason)))].join(", ");
    parts.push(`skipped ${String(result.skipped.length)} (${reasons})`);
  }
  if (result.failed.length > 0) parts.push(`${String(result.failed.length)} failed`);
  return parts.join(" · ");
}

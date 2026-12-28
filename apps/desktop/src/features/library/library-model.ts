/** Labels, filters and display helpers for the Library screen. */
import type { Category, CategoryCounts, LibraryItem } from "@rdownloader/shared";

import { formatBytes, formatDuration } from "@/lib/format";

export type LibraryFilter = Category | "all" | "duplicates";

export const FILTERS: readonly {
  key: LibraryFilter;
  label: string;
  count: keyof CategoryCounts;
}[] = [
  { key: "all", label: "All", count: "all" },
  { key: "video", label: "Videos", count: "video" },
  { key: "audio", label: "Audio", count: "audio" },
  { key: "podcast", label: "Podcasts", count: "podcast" },
  { key: "course", label: "Courses", count: "course" },
  { key: "image", label: "Images", count: "image" },
  { key: "document", label: "Documents", count: "document" },
  { key: "other", label: "Other", count: "other" },
  { key: "duplicates", label: "Duplicates", count: "duplicates" },
];

export const CATEGORY_LABEL: Record<Category, string> = {
  video: "Video",
  audio: "Audio",
  podcast: "Podcast",
  course: "Course",
  image: "Image",
  document: "Document",
  other: "Other",
};

export const CATEGORIES = Object.keys(CATEGORY_LABEL) as Category[];

/** Short media format from ffprobe's container list or the extension. */
export function formatLabel(item: Pick<LibraryItem, "container" | "filename">): string | null {
  const ext = item.filename.includes(".")
    ? item.filename.split(".").pop()?.toLowerCase()
    : undefined;
  if (ext && ext.length <= 5) return ext.toUpperCase();
  const first = item.container?.split(",")[0];
  return first ? first.toUpperCase() : null;
}

export function resolutionLabel(width: number | null, height: number | null): string | null {
  if (!width || !height) return null;
  const short = Math.min(width, height);
  const named =
    short >= 2160
      ? "4K"
      : short >= 1440
        ? "1440p"
        : short >= 1080
          ? "1080p"
          : short >= 720
            ? "720p"
            : null;
  return named ?? `${String(width)}×${String(height)}`;
}

/** "12m 3s · 1080p · MP4 · 340 MB". */
export function facts(item: LibraryItem): string {
  return [
    item.duration !== null && item.duration > 0 ? formatDuration(item.duration) : null,
    resolutionLabel(item.width, item.height),
    formatLabel(item),
    item.sizeBytes !== null ? formatBytes(item.sizeBytes) : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

/**
 * URL of a generated thumbnail, served by the app's `thumb:` scheme (by id
 * only). `updatedAt` busts the webview cache when it's regenerated.
 */
export function thumbnailUrl(
  item: Pick<LibraryItem, "id" | "updatedAt">,
  windows = isWindows(),
): string {
  const base = windows ? "http://thumb.localhost" : "thumb://localhost";
  return `${base}/${item.id}.jpg?v=${encodeURIComponent(item.updatedAt)}`;
}

function isWindows(): boolean {
  return typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
}

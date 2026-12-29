import type { BridgeTask } from "@rdownloader/shared";

import type { ConnectionStatus } from "@/background/native-bridge";
import type { DetectedMedia } from "@/lib/detect";
import type { Settings } from "@/lib/settings";

/** Media found in one open tab. */
export interface TabGroup {
  tabId: number;
  title: string;
  media: DetectedMedia[];
}

/** Snapshot the service worker pushes to an open popup. */
export interface PopupState {
  status: ConnectionStatus;
  /** Whether the optional `<all_urls>` permission (network detection) is granted. */
  detection: boolean;
  settings: Settings;
  /** Media in the watched tab, after the settings filter. */
  media: DetectedMedia[];
  /** Media across all open tabs, after the filter, each URL once. */
  allTabs: TabGroup[];
  downloads: BridgeTask[];
  lastError: string | null;
}

const ACTIVE = new Set(["queued", "downloading", "paused", "extracting", "processing"]);

/** Unfinished first (newest first is the host's order), then up to 5 recent finished. */
export function visibleDownloads(downloads: readonly BridgeTask[]): BridgeTask[] {
  const active = downloads.filter((d) => ACTIVE.has(d.status));
  const done = downloads.filter((d) => !ACTIVE.has(d.status)).slice(0, 5);
  return [...active, ...done];
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v.toFixed(i === 0 || v >= 100 ? 0 : 1)} ${units[i] ?? "B"}`;
}

export function percent(task: BridgeTask): number | undefined {
  if (task.status === "completed") return 100;
  if (!task.totalBytes) return undefined;
  return Math.min(100, Math.round((task.downloadedBytes / task.totalBytes) * 100));
}

export const STATUS_TEXT: Record<ConnectionStatus, string> = {
  unknown: "Not connected",
  connecting: "Connecting…",
  connected: "Connected to RDownloader",
  "app-offline": "RDownloader isn't running",
  "host-missing": "Native host not installed",
};

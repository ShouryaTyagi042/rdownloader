import type { DownloadTask, ProgressUpdate } from "@rdownloader/shared";

/** Downloads keyed by id plus display order (newest first). */
export interface DownloadCollection {
  byId: Readonly<Record<string, DownloadTask>>;
  order: readonly string[];
}

export const EMPTY_COLLECTION: DownloadCollection = { byId: {}, order: [] };

export function fromList(tasks: readonly DownloadTask[]): DownloadCollection {
  const byId: Record<string, DownloadTask> = {};
  for (const task of tasks) byId[task.id] = task;
  return { byId, order: tasks.map((t) => t.id) };
}

/** Inserts a new download at the top or replaces an existing one in place. */
export function upsert(collection: DownloadCollection, task: DownloadTask): DownloadCollection {
  const exists = task.id in collection.byId;
  return {
    byId: { ...collection.byId, [task.id]: task },
    order: exists ? collection.order : [task.id, ...collection.order],
  };
}

/** Applies live progress. Only downloads currently transferring take speed figures. */
export function applyProgress(
  collection: DownloadCollection,
  updates: readonly ProgressUpdate[],
): DownloadCollection {
  if (updates.length === 0) return collection;
  const byId = { ...collection.byId };
  for (const update of updates) {
    const task = byId[update.id];
    if (!task) continue;
    const sizes = {
      downloadedBytes: Math.max(task.downloadedBytes, update.downloadedBytes),
      totalBytes: update.totalBytes ?? task.totalBytes,
    };
    byId[update.id] =
      task.status === "downloading"
        ? { ...task, ...sizes, speedBps: update.speedBps, connections: update.connections }
        : { ...task, ...sizes };
  }
  return { ...collection, byId };
}

/** Name to show: the file name once known, otherwise the URL's last segment. */
export function displayName(task: DownloadTask): string {
  if (task.filename) return task.filename;
  try {
    const segment = new URL(task.url).pathname.split("/").filter(Boolean).pop();
    return segment ? decodeURIComponent(segment) : new URL(task.url).host;
  } catch {
    return task.url;
  }
}

export type DownloadAction = "pause" | "resume" | "cancel" | "retry";

/** Actions the backend accepts in each state (mirrors the transition table). */
export function availableActions(task: DownloadTask): readonly DownloadAction[] {
  switch (task.status) {
    case "queued":
    case "extracting":
    case "downloading":
      return ["pause", "cancel"];
    case "paused":
      return ["resume", "cancel"];
    case "failed":
      return ["retry"];
    case "processing":
      return ["cancel"];
    case "completed":
    case "cancelled":
      return [];
  }
}

export type DownloadGroup = "active" | "finished";

/** Unfinished work first, then history. */
export function groupOf(task: DownloadTask): DownloadGroup {
  return task.status === "completed" || task.status === "cancelled" ? "finished" : "active";
}

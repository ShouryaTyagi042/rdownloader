import type { DownloadTask, ProgressUpdate } from "@rdownloader/shared";

/** Downloads keyed by id plus arrival order (newest first). */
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

export function remove(collection: DownloadCollection, id: string): DownloadCollection {
  if (!(id in collection.byId)) return collection;
  const byId = { ...collection.byId };
  // eslint-disable-next-line @typescript-eslint/no-dynamic-delete -- keyed by download id
  delete byId[id];
  return { byId, order: collection.order.filter((x) => x !== id) };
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

export function tasksOf(collection: DownloadCollection): DownloadTask[] {
  return collection.order.flatMap((id) => {
    const task = collection.byId[id];
    return task ? [task] : [];
  });
}

/** Name to show: media title, else the file name, else the URL's last segment. */
export function displayName(task: DownloadTask): string {
  if (task.title) return task.title;
  if (task.filename) return task.filename;
  try {
    const url = new URL(task.url);
    const segment = url.pathname.split("/").filter(Boolean).pop();
    return segment ? decodeURIComponent(segment) : url.host;
  } catch {
    return task.url;
  }
}

// ── grouping, filtering, search ────────────────────────────────────────────

export type DownloadGroup = "active" | "queued" | "failed" | "finished";

export function groupOf(task: DownloadTask): DownloadGroup {
  switch (task.status) {
    case "downloading":
    case "extracting":
    case "processing":
      return "active";
    case "queued":
    case "paused":
      return "queued";
    case "failed":
      return "failed";
    case "completed":
    case "cancelled":
      return "finished";
  }
}

export const GROUP_LABEL: Record<DownloadGroup, string> = {
  active: "Downloading",
  queued: "Queued",
  failed: "Failed",
  finished: "Finished",
};

export const GROUP_ORDER: readonly DownloadGroup[] = ["active", "queued", "failed", "finished"];

export type DownloadFilter = "all" | "active" | "queued" | "completed" | "failed";

export const FILTERS: readonly { key: DownloadFilter; label: string }[] = [
  { key: "all", label: "All" },
  { key: "active", label: "Active" },
  { key: "queued", label: "Queued" },
  { key: "completed", label: "Completed" },
  { key: "failed", label: "Failed" },
];

export function matchesFilter(task: DownloadTask, filter: DownloadFilter): boolean {
  switch (filter) {
    case "all":
      return true;
    case "active":
      return groupOf(task) === "active";
    case "queued":
      return groupOf(task) === "queued";
    case "completed":
      return task.status === "completed";
    case "failed":
      return task.status === "failed" || task.status === "cancelled";
  }
}

/** Case-insensitive match on the display name and the URL. */
export function matchesSearch(task: DownloadTask, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (q === "") return true;
  return displayName(task).toLowerCase().includes(q) || task.url.toLowerCase().includes(q);
}

/** Waiting downloads in the order the engine will start them. */
export function compareQueue(a: DownloadTask, b: DownloadTask): number {
  return b.priority - a.priority || a.createdAt.localeCompare(b.createdAt);
}

export interface DownloadSection {
  group: DownloadGroup;
  tasks: DownloadTask[];
}

/** Filtered, searched downloads split into display sections. */
export function sections(
  collection: DownloadCollection,
  filter: DownloadFilter,
  query: string,
): DownloadSection[] {
  const visible = tasksOf(collection).filter(
    (t) => matchesFilter(t, filter) && matchesSearch(t, query),
  );
  return GROUP_ORDER.map((group) => {
    const tasks = visible.filter((t) => groupOf(t) === group);
    if (group === "queued") tasks.sort(compareQueue);
    return { group, tasks };
  }).filter((s) => s.tasks.length > 0);
}

export function filterCounts(collection: DownloadCollection): Record<DownloadFilter, number> {
  const tasks = tasksOf(collection);
  const count = (f: DownloadFilter) => tasks.filter((t) => matchesFilter(t, f)).length;
  return {
    all: tasks.length,
    active: count("active"),
    queued: count("queued"),
    completed: count("completed"),
    failed: count("failed"),
  };
}

// ── actions ────────────────────────────────────────────────────────────────

export type DownloadAction =
  | "pause"
  | "resume"
  | "cancel"
  | "retry"
  | "open"
  | "reveal"
  | "moveTop"
  | "moveBottom"
  | "openPage"
  | "remove";

/** Shown as icon buttons on the row. */
export function primaryActions(task: DownloadTask): readonly DownloadAction[] {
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
      return ["open", "reveal"];
    case "cancelled":
      return [];
  }
}

/** Shown in the row's "More" menu. */
export function menuActions(task: DownloadTask): readonly DownloadAction[] {
  const page: DownloadAction[] = task.pageUrl ? ["openPage"] : [];
  return [...page, ...stateMenuActions(task)];
}

function stateMenuActions(task: DownloadTask): readonly DownloadAction[] {
  switch (task.status) {
    case "queued":
    case "paused":
      return ["moveTop", "moveBottom"];
    case "completed":
    case "cancelled":
    case "failed":
      return ["remove"];
    case "extracting":
    case "downloading":
    case "processing":
      return [];
  }
}

/** Every action the backend accepts in this state (mirrors the transition table). */
export function availableActions(task: DownloadTask): readonly DownloadAction[] {
  return [...primaryActions(task), ...menuActions(task)];
}

// ── header summary ─────────────────────────────────────────────────────────

export interface QueueSummary {
  downloading: number;
  waiting: number;
  paused: number;
}

export function queueSummary(collection: DownloadCollection): QueueSummary {
  const tasks = tasksOf(collection);
  return {
    downloading: tasks.filter((t) => groupOf(t) === "active").length,
    waiting: tasks.filter((t) => t.status === "queued").length,
    paused: tasks.filter((t) => t.status === "paused").length,
  };
}

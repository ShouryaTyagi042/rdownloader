import type { DetectedMedia } from "./detect";

/** Detected media per tab id. Stored in chrome.storage.session. */
export type TabMedia = Readonly<Record<string, readonly DetectedMedia[]>>;

export const MAX_PER_TAB = 200;

/** Adds items to a tab, de-duplicated by URL. Network data refines page hints. */
export function addMedia(
  state: TabMedia,
  tabId: number,
  items: readonly DetectedMedia[],
): TabMedia {
  const key = String(tabId);
  const current = [...(state[key] ?? [])];
  let changed = false;
  for (const item of items) {
    const index = current.findIndex((m) => m.url === item.url);
    if (index === -1) {
      if (current.length >= MAX_PER_TAB) continue;
      current.push(item);
      changed = true;
    } else {
      const existing = current[index];
      if (existing && item.source === "network" && existing.source === "page") {
        current[index] = { ...existing, ...item };
        changed = true;
      }
    }
  }
  return changed ? { ...state, [key]: current } : state;
}

export function clearTab(state: TabMedia, tabId: number): TabMedia {
  const key = String(tabId);
  if (!(key in state)) return state;
  const next = { ...state };
  // eslint-disable-next-line @typescript-eslint/no-dynamic-delete -- keyed by tab id
  delete next[key];
  return next;
}

export function mediaFor(state: TabMedia, tabId: number): readonly DetectedMedia[] {
  return state[String(tabId)] ?? [];
}

/** Badge text: number of downloadable items, or empty. */
export function badgeText(state: TabMedia, tabId: number): string {
  const n = mediaFor(state, tabId).filter((m) => m.downloadable).length;
  if (n === 0) return "";
  return n > 99 ? "99+" : String(n);
}

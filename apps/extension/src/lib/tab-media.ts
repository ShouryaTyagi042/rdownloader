import type { DetectedMedia } from "./detect";
import { groupMedia, type MediaGroup } from "./groups";
import { mediaKey } from "./identity";

/** Detected media per tab id. Stored in chrome.storage.session. */
export type TabMedia = Readonly<Record<string, readonly DetectedMedia[]>>;

export const MAX_PER_TAB = 200;

/**
 * Combines two sightings of the same file. Network data refines page hints,
 * but the page knows best which video and quality an item is. The newest URL wins, as
 * its signature expires last.
 */
function merge(old: DetectedMedia, item: DetectedMedia): DetectedMedia {
  const fromPage = item.source === "page" ? item : old;
  const other = fromPage === item ? old : item;
  const base =
    item.source === "network" ? item : old.source === "page" ? { ...old, url: item.url } : old;
  const merged: DetectedMedia = {
    ...base,
    sizeBytes: old.sizeBytes ?? item.sizeBytes,
    height: fromPage.height ?? other.height,
    group: fromPage.group ?? other.group,
    title: fromPage.title ?? other.title,
  };
  const same = (Object.keys(merged) as (keyof DetectedMedia)[]).every((k) => merged[k] === old[k]);
  return same ? old : merged;
}

/** Adds items to a tab, one per file. */
export function addMedia(
  state: TabMedia,
  tabId: number,
  items: readonly DetectedMedia[],
): TabMedia {
  const key = String(tabId);
  const current = [...(state[key] ?? [])];
  let changed = false;
  for (const item of items) {
    const index = current.findIndex((m) => mediaKey(m.url) === mediaKey(item.url));
    if (index === -1) {
      if (current.length >= MAX_PER_TAB) continue;
      current.push(item);
      changed = true;
    } else {
      const existing = current[index];
      const merged = existing && merge(existing, item);
      if (merged && merged !== existing) {
        current[index] = merged;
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

/** Badge text: number of downloadable videos and files that pass `keep`, or empty. */
export function badgeText(
  state: TabMedia,
  tabId: number,
  keep: (g: MediaGroup) => boolean = () => true,
): string {
  const n = groupMedia(mediaFor(state, tabId)).filter(
    (g) => g.variants[0]?.downloadable && keep(g),
  ).length;
  if (n === 0) return "";
  return n > 99 ? "99+" : String(n);
}

/** Records a looked-up size on every tab that has this file. */
export function setSize(state: TabMedia, url: string, sizeBytes: number): TabMedia {
  const key = mediaKey(url);
  const matches = (m: DetectedMedia) => m.sizeBytes === null && mediaKey(m.url) === key;
  let next: Record<string, readonly DetectedMedia[]> | null = null;
  for (const [tab, items] of Object.entries(state)) {
    if (!items.some(matches)) continue;
    next ??= { ...state };
    next[tab] = items.map((m) => (matches(m) ? { ...m, sizeBytes } : m));
  }
  return next ?? state;
}

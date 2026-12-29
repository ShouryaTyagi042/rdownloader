/** Turns detected files into one entry per video, with its qualities. Pure functions. */
import { MIN_NETWORK_BYTES, extensionOf, type DetectedMedia } from "./detect";
import { familyKey, mediaKey } from "./identity";
import type { Quality } from "./settings";
import { cleanPageTitle, fileNameFromTitle, saysNothing, siteNamesOf, usefulTitle } from "./title";

export interface MediaGroup {
  /** Stays the same while more qualities of the video are found. */
  id: string;
  /** Same video in different qualities, best first. Other media has just one. */
  variants: DetectedMedia[];
}

const hasQualities = (m: DetectedMedia) => m.kind === "video" || m.kind === "stream";

/** Everything that ties an item to others; sharing one link means same entry. */
function linksOf(m: DetectedMedia): string[] {
  const links = [`url:${mediaKey(m.url)}`];
  // The same file served by several hosts: equal name and exact size.
  if (m.kind !== "stream" && m.filename && (m.sizeBytes ?? 0) >= MIN_NETWORK_BYTES) {
    links.push(`file:${m.filename}:${String(m.sizeBytes)}`);
  }
  if (hasQualities(m)) {
    links.push(`family:${m.kind}:${familyKey(m.url)}`);
    if (m.group) links.push(`page:${m.kind}:${m.group}`);
  }
  return links;
}

function isSameFile(a: DetectedMedia, b: DetectedMedia): boolean {
  if (mediaKey(a.url) === mediaKey(b.url)) return true;
  return (
    a.kind !== "stream" &&
    a.filename !== null &&
    a.filename === b.filename &&
    a.sizeBytes !== null &&
    a.sizeBytes >= MIN_NETWORK_BYTES &&
    a.sizeBytes === b.sizeBytes
  );
}

/** Names every variant after the video's title, if it has one. */
function named(variants: readonly DetectedMedia[], title: string | null): DetectedMedia[] {
  if (title === null) return [...variants];
  return variants.map((m) => ({
    ...m,
    title,
    filename: fileNameFromTitle(title, m) ?? m.filename,
  }));
}

/**
 * Falls back to the tab's title for a page's only video when nothing better is
 * known: no title on the page, and a link name like "360.mp4".
 */
export function nameFromTab(
  groups: readonly MediaGroup[],
  tab: { title?: string | undefined; url?: string | undefined },
): MediaGroup[] {
  const videos = groups.filter((g) => g.variants[0]?.kind === "video");
  const [only] = videos;
  const host = tab.url && URL.canParse(tab.url) ? new URL(tab.url).hostname : "";
  const title = usefulTitle(cleanPageTitle(tab.title ?? "", siteNamesOf(host)));
  if (!only || videos.length > 1 || !title) return [...groups];
  if (only.variants.some((m) => m.title !== null || !saysNothing(m.filename ?? ""))) {
    return [...groups];
  }
  return groups.map((g) => (g === only ? { ...g, variants: named(g.variants, title) } : g));
}

/** Groups items in the order they were found, dropping duplicates. */
export function groupMedia(items: readonly DetectedMedia[]): MediaGroup[] {
  /** Each group with its place in the list. */
  const groups = new Map<DetectedMedia[], number>();
  let order = 0;
  const byLink = new Map<string, DetectedMedia[]>();
  for (const item of items) {
    const links = linksOf(item);
    // One item can connect groups that looked unrelated until now.
    const joined = [...new Set(links.map((l) => byLink.get(l)))]
      .filter((g) => g !== undefined)
      .sort((a, b) => (groups.get(a) ?? 0) - (groups.get(b) ?? 0));
    const target = joined[0] ?? [];
    if (!groups.has(target)) groups.set(target, order++);
    for (const other of joined.slice(1)) {
      target.push(...other);
      groups.delete(other);
      for (const [link, g] of byLink) if (g === other) byLink.set(link, target);
    }
    if (!target.some((m) => isSameFile(m, item))) target.push(item);
    for (const link of links) byLink.set(link, target);
  }
  return [...groups.keys()].map((variants) => ({
    id: mediaKey(variants[0]?.url ?? ""),
    variants: named(
      variants.toSorted((a, b) => (b.height ?? 0) - (a.height ?? 0)),
      variants.find((m) => m.title !== null)?.title ?? null,
    ),
  }));
}

/**
 * The variant to download: the one picked for this video, else the best one
 * not above the preferred quality, else the lowest above it.
 */
export function chooseVariant(
  group: MediaGroup,
  quality: Quality,
  picked?: string,
): DetectedMedia | undefined {
  const { variants } = group; // best first, unknown heights last
  const byHand = variants.find((m) => mediaKey(m.url) === picked);
  if (byHand) return byHand;
  if (quality === "best") return variants[0];
  const known = variants.filter((m) => m.height !== null);
  return known.find((m) => (m.height ?? 0) <= quality) ?? known.at(-1) ?? variants[0];
}

/** Short names for a group's variants, e.g. "720p", or "720p WEBM" to tell two apart. */
export function variantLabels(variants: readonly DetectedMedia[]): string[] {
  const height = (m: DetectedMedia) => (m.height === null ? null : `${String(m.height)}p`);
  const container = (m: DetectedMedia) => extensionOf(m.url)?.toUpperCase() ?? null;
  const used = new Map<string, number>();
  return variants.map((m) => {
    const clash = variants.some((o) => o !== m && o.height === m.height);
    const label =
      [height(m), clash || m.height === null ? container(m) : null].filter(Boolean).join(" ") ||
      "Unknown quality";
    const n = (used.get(label) ?? 0) + 1;
    used.set(label, n);
    return n > 1 ? `${label} (${String(n)})` : label;
  });
}

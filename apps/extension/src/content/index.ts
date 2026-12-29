/**
 * Injected on demand (when the popup opens) to list media on the page.
 * It only reports what it finds; it can't start downloads.
 */
import { classify, fileNameFromUrl, isHttpUrl, type MediaKind } from "@/lib/detect";
import {
  heightFromLabel,
  heightFromText,
  heightFromUrl,
  mediaKey,
  withoutQuality,
} from "@/lib/identity";
import { mainVideo, titleOf } from "@/lib/page-title";
import { saysNothing, usefulTitle } from "@/lib/title";

interface Found {
  url: string;
  kind?: MediaKind;
  height?: number;
  group?: string;
  title?: string;
}

const MIN_IMAGE_WIDTH = 400;
/** Attributes where video players put a source's quality. */
const QUALITY_ATTRIBUTES = ["size", "res", "label", "title", "data-quality", "data-res"];
const found = new Map<string, Found>();

function add(raw: string | null | undefined, hint?: MediaKind): Found | null {
  if (!raw || !URL.canParse(raw, document.baseURI)) return null;
  const url = new URL(raw, document.baseURI).href;
  if (!isHttpUrl(url) || url.length > 8192) return null;
  let item = found.get(url);
  if (!item) {
    item = hint ? { url, kind: hint } : { url };
    found.set(url, item);
  }
  return item;
}

/** Marks items as qualities of one video. The id depends only on their URLs. */
function link(items: Found[]): void {
  const first = items[0];
  if (!first || items.length < 2) return;
  const group = items.find((i) => i.group)?.group ?? mediaKey(first.url).slice(0, 8192);
  for (const item of items) item.group ??= group;
}

const players = new Map<HTMLMediaElement, Found[]>();
for (const el of document.querySelectorAll<HTMLMediaElement>("video, audio")) {
  const hint: MediaKind = el.tagName === "VIDEO" ? "video" : "audio";
  const items: Found[] = [];
  for (const source of el.querySelectorAll<HTMLSourceElement>("source[src]")) {
    const item = add(source.src, hint);
    if (!item) continue;
    items.push(item);
    for (const name of QUALITY_ATTRIBUTES) {
      const height = heightFromLabel(source.getAttribute(name));
      if (height !== null) item.height ??= height;
    }
  }
  const playing = add(el.currentSrc || el.src, hint);
  if (playing) {
    if (!items.includes(playing)) items.push(playing);
    // The decoded size, unless a quality is named or it's an adaptive stream.
    if (
      el instanceof HTMLVideoElement &&
      classify(playing.url) !== "stream" &&
      heightFromUrl(playing.url) === null
    ) {
      const height = Math.min(el.videoWidth, el.videoHeight);
      if (height >= 100 && height <= 8640) playing.height ??= height;
    }
  }
  if (hint === "video") link(items);
  if (items.length > 0) players.set(el, items);
}
const main = mainVideo([...players.keys()]);
for (const [el, items] of players) {
  const title = titleOf(el, main);
  if (title) for (const item of items) item.title ??= title;
}

/** Links that differ only in quality ("360p", "720p"), by the element holding them. */
const qualityLinks = new Map<Element, Map<string, Found[]>>();
for (const a of document.querySelectorAll<HTMLAnchorElement>("a[href]")) {
  const kind = classify(a.href);
  if (!kind) continue;
  const item = add(a.href);
  if (!item || (kind !== "video" && kind !== "stream")) continue;
  const text = (a.textContent || a.title).slice(0, 200);
  // The link's text names the video when its file name ("360.mp4") doesn't.
  if (saysNothing(fileNameFromUrl(a.href) ?? "")) {
    const title = usefulTitle(text.replace(/[([]?\b\d{3,4}p\d*\b[)\]]?/gi, " "));
    if (title) item.title ??= title;
  }
  const height = heightFromText(text);
  if (height === null) continue;
  item.height ??= height;
  const parent = a.parentElement;
  const holder = parent?.tagName === "LI" ? parent.parentElement : parent;
  if (!holder) continue;
  const byText = qualityLinks.get(holder) ?? new Map<string, Found[]>();
  const rest = withoutQuality(text);
  byText.set(rest, [...(byText.get(rest) ?? []), item]);
  qualityLinks.set(holder, byText);
}
for (const items of [...qualityLinks.values()].flatMap((byText) => [...byText.values()])) {
  // A quality listed twice means the list holds several videos: leave it alone.
  const unique = [...new Set(items)];
  if (new Set(unique.map((i) => i.height)).size === unique.length) link(unique);
}
for (const img of document.querySelectorAll<HTMLImageElement>("img")) {
  if (img.naturalWidth >= MIN_IMAGE_WIDTH) add(img.currentSrc || img.src, "image");
}

void chrome.runtime.sendMessage({
  type: "content.pageMedia",
  pageUrl: location.href.slice(0, 8192),
  items: [...found.values()].slice(0, 500),
});

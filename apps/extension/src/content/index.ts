/**
 * Injected on demand (when the popup opens) to list media on the page.
 * It only reports what it finds; it can't start downloads.
 */
import { classify, isHttpUrl, type MediaKind } from "@/lib/detect";

const MIN_IMAGE_WIDTH = 400;
const found = new Map<string, MediaKind | undefined>();

function add(raw: string | null | undefined, hint?: MediaKind): void {
  if (!raw) return;
  let url: string;
  try {
    url = new URL(raw, document.baseURI).href;
  } catch {
    return;
  }
  if (isHttpUrl(url) && !found.has(url)) found.set(url, hint);
}

for (const el of document.querySelectorAll<HTMLMediaElement>("video, audio")) {
  const hint: MediaKind = el.tagName === "VIDEO" ? "video" : "audio";
  add(el.currentSrc || el.src, hint);
  for (const source of el.querySelectorAll<HTMLSourceElement>("source[src]")) add(source.src, hint);
}
for (const a of document.querySelectorAll<HTMLAnchorElement>("a[href]")) {
  if (classify(a.href)) add(a.href);
}
for (const img of document.querySelectorAll<HTMLImageElement>("img")) {
  if (img.naturalWidth >= MIN_IMAGE_WIDTH) add(img.currentSrc || img.src, "image");
}

void chrome.runtime.sendMessage({
  type: "content.pageMedia",
  pageUrl: location.href.slice(0, 8192),
  items: [...found].slice(0, 500).map(([url, kind]) => (kind ? { url, kind } : { url })),
});

/** Classifies URLs and HTTP responses as downloadable media. Pure functions. */
import { heightFromUrl, withoutRange } from "./identity";

export type MediaKind = "video" | "audio" | "image" | "archive" | "document" | "stream";

export interface DetectedMedia {
  url: string;
  kind: MediaKind;
  filename: string | null;
  sizeBytes: number | null;
  contentType: string | null;
  /** Where it was found: network traffic, the page's DOM, or a link. */
  source: "network" | "page";
  /** Streams (HLS/DASH) need extraction (Phase 4) and can't be sent yet. */
  downloadable: boolean;
  /** Video quality as a height in pixels (720 for 720p), if known. */
  height: number | null;
  /** Items the page offers as qualities of one video share this value. */
  group: string | null;
  /** The video's title on the page, if one was found. */
  title: string | null;
}

const BY_EXTENSION: Record<string, MediaKind> = {
  mp4: "video",
  webm: "video",
  mp3: "audio",
  m4a: "audio",
  wav: "audio",
  flac: "audio",
  zip: "archive",
  pdf: "document",
  jpg: "image",
  jpeg: "image",
  png: "image",
  gif: "image",
  webp: "image",
  avif: "image",
  svg: "image",
  m3u8: "stream",
  mpd: "stream",
};

const STREAM_TYPES = [
  "application/vnd.apple.mpegurl",
  "application/x-mpegurl",
  "audio/mpegurl",
  "application/dash+xml",
];

/** Network responses smaller than this are ignored (thumbnails, beacons). */
export const MIN_NETWORK_BYTES = 64 * 1024;

export function isHttpUrl(url: string): boolean {
  return /^https?:\/\//i.test(url);
}

export function extensionOf(url: string): string | null {
  try {
    const last = new URL(url).pathname.split("/").pop() ?? "";
    const dot = last.lastIndexOf(".");
    return dot > 0 ? last.slice(dot + 1).toLowerCase() : null;
  } catch {
    return null;
  }
}

export function fileNameFromUrl(url: string): string | null {
  try {
    const last = new URL(url).pathname.split("/").filter(Boolean).pop();
    if (!last) return null;
    const name = decodeURIComponent(last);
    return /[/\\]/.test(name) || name === ".." ? null : name;
  } catch {
    return null;
  }
}

export function kindFromContentType(contentType: string | null | undefined): MediaKind | null {
  if (!contentType) return null;
  const type = contentType.split(";")[0]?.trim().toLowerCase() ?? "";
  if (STREAM_TYPES.includes(type)) return "stream";
  // MPEG-TS segments are pieces of a stream, not files to download.
  if (type === "video/mp2t") return null;
  if (type.startsWith("video/")) return "video";
  if (type.startsWith("audio/")) return "audio";
  if (type.startsWith("image/")) return "image";
  if (type === "application/zip" || type === "application/x-zip-compressed") return "archive";
  if (type === "application/pdf") return "document";
  return null;
}

/** Kind by file extension first, then by Content-Type. */
export function classify(url: string, contentType?: string | null): MediaKind | null {
  if (!isHttpUrl(url)) return null;
  const ext = extensionOf(url);
  return (ext ? BY_EXTENSION[ext] : undefined) ?? kindFromContentType(contentType);
}

interface Header {
  name: string;
  value?: string | undefined;
}

function header(headers: readonly Header[] | undefined, name: string): string | null {
  return headers?.find((h) => h.name.toLowerCase() === name)?.value ?? null;
}

/** Total size from Content-Range (ranged media requests) or Content-Length. */
export function sizeFromHeaders(headers: readonly Header[] | undefined): number | null {
  const range = header(headers, "content-range")?.match(/\/(\d+)\s*$/);
  const value = range?.[1] ?? header(headers, "content-length");
  const n = value ? Number.parseInt(value, 10) : Number.NaN;
  return Number.isFinite(n) && n >= 0 ? n : null;
}

/** Media found in network traffic, or `null` if the response isn't interesting. */
export function fromResponse(details: {
  url: string;
  type: string;
  statusCode?: number | undefined;
  responseHeaders?: readonly Header[] | undefined;
}): DetectedMedia | null {
  if (details.type === "image") return null; // page images are too noisy
  if (details.statusCode !== undefined && (details.statusCode < 200 || details.statusCode >= 300)) {
    return null;
  }
  const contentType = header(details.responseHeaders, "content-type");
  const kind = classify(details.url, contentType);
  if (!kind) return null;
  const url = withoutRange(details.url);
  const responseBytes = sizeFromHeaders(details.responseHeaders);
  if (kind !== "stream" && responseBytes !== null && responseBytes < MIN_NETWORK_BYTES) {
    return null;
  }
  return {
    url,
    kind,
    filename: fileNameFromUrl(url),
    // A piece requested through URL parameters says nothing about the whole file.
    sizeBytes: url === details.url ? responseBytes : null,
    contentType,
    source: "network",
    downloadable: kind !== "stream",
    height: qualityOf(url, kind),
    group: null,
    title: null,
  };
}

function qualityOf(url: string, kind: MediaKind): number | null {
  return kind === "video" || kind === "stream" ? heightFromUrl(url) : null;
}

/** What the page's markup says about an item, beyond its URL. */
export interface PageHints {
  height?: number | undefined;
  group?: string | undefined;
  title?: string | undefined;
}

/** Media found by the content script (links, <video>, <audio>, <img>). */
export function fromPage(
  rawUrl: string,
  hint?: MediaKind,
  hints: PageHints = {},
): DetectedMedia | null {
  const kind = classify(rawUrl) ?? hint ?? null;
  if (!kind || !isHttpUrl(rawUrl)) return null;
  const url = withoutRange(rawUrl);
  return {
    url,
    kind,
    filename: fileNameFromUrl(url),
    sizeBytes: null,
    contentType: null,
    source: "page",
    downloadable: kind !== "stream",
    height: hints.height ?? qualityOf(url, kind),
    group: hints.group ?? null,
    title: hints.title ?? null,
  };
}

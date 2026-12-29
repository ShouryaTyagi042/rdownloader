/** Readable file names from video titles. Pure functions. */
import { extensionOf } from "./detect";
import { heightFromLabel, withoutQuality } from "./identity";

export const MAX_TITLE_CHARS = 300;
/** The app and most file systems allow 255 bytes; this leaves room for " (1).webm". */
const MAX_NAME_BYTES = 200;

const EXTENSION_BY_TYPE: Record<string, string> = {
  "video/mp4": "mp4",
  "video/webm": "webm",
  "video/quicktime": "mov",
  "video/x-matroska": "mkv",
  "audio/mpeg": "mp3",
  "audio/mp4": "m4a",
};

/** Words that say nothing about which video it is. */
const FILLER = new Set(
  "video videos movie index master playlist file download media stream source output play player get watch view default main hd sd fhd uhd full click here link save open now again this the to mp4 webm mov mkv m3u8 mpd".split(
    " ",
  ),
);

export function tidy(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim().slice(0, MAX_TITLE_CHARS);
}

/** Whether a file name or label is only ids, numbers, qualities and filler words. */
export function saysNothing(text: string): boolean {
  return withoutQuality(text)
    .split(" ")
    .every(
      (word) =>
        word.length < 2 ||
        FILLER.has(word) ||
        /^\d+p?$/.test(word) ||
        // Hashes and random ids mix digits and letters.
        (/\d/.test(word) && (/^[0-9a-f]{8,}$/.test(word) || word.length >= 16)),
    );
}

/** A label usable as a title: not empty, a quality or filler. */
export function usefulTitle(text: string | null | undefined): string | null {
  const title = tidy(text);
  return title && heightFromLabel(title) === null && !saysNothing(title) ? title : null;
}

const letters = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** Drops unread counters and the site's name from a page title. */
export function cleanPageTitle(raw: string, siteNames: readonly string[]): string {
  const title = tidy(raw).replace(/^\(\d+\+?\)\s*/, "");
  const sites = siteNames.map(letters).filter(Boolean);
  const parts = title.split(/\s+[|\-–—·•»]\s+/);
  const last = parts.at(-1);
  if (parts.length > 1 && last && sites.includes(letters(last))) {
    return title.slice(0, title.length - last.length).replace(/\s+[|\-–—·•»]\s+$/, "");
  }
  return title;
}

/** Names a site may use for itself, from its host: "www.example.com" → example.com, example. */
export function siteNamesOf(host: string): string[] {
  const bare = host.replace(/^www\./, "");
  return [bare, bare.split(".").at(-2) ?? bare];
}

/** `title` as a safe file name for this file, or `null` if its type isn't known. */
export function fileNameFromTitle(
  title: string,
  file: { url: string; contentType: string | null },
): string | null {
  const type = file.contentType?.split(";")[0]?.trim().toLowerCase() ?? "";
  const fromUrl = extensionOf(file.url);
  const known = fromUrl && /^(mp4|webm|mov|mkv|m4v|mp3|m4a|wav|flac|m3u8|mpd)$/.test(fromUrl);
  const extension = known ? fromUrl : EXTENSION_BY_TYPE[type];
  if (!extension) return null;
  const safe = title
    .replace(/[\p{Cc}\p{Zl}\p{Zp}]/gu, " ")
    // Invisible characters, such as those that reverse text direction. Joiners
    // stay: emoji and several scripts need them.
    .replace(/[\u200b\u200e\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, "")
    .replace(/\s*[/\\:|]\s*/g, " - ")
    .replace(/[*?"<>]/g, "")
    .replace(/\s+/g, " ");
  let name = "";
  let bytes = 0;
  for (const char of safe) {
    bytes += new TextEncoder().encode(char).length;
    if (bytes > MAX_NAME_BYTES) break;
    name += char;
  }
  name = name.replace(/^[\s.-]+|[\s.-]+$/g, "");
  return name ? `${name}.${extension}` : null;
}

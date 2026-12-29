/**
 * Decides when two URLs are the same file, and when they are the same video in
 * another quality. Pure functions.
 */

/** Click tracking and cache busters: never part of what a URL points to. */
const NOISE_PARAM = /^(utm_\w+|fbclid|gclid|msclkid|_|cb|cachebuster|nocache)$/i;
/** Signatures and expiry times, which change on every page load. */
const SIGNATURE_PARAM =
  /^(x-amz-\w[\w-]*|x-goog-\w[\w-]*|awsaccesskeyid|googleaccessid|token|expires?|exp|signature|sig|policy|key-pair-id|hdnts|hdnea)$/i;
/** Query parameters that name a quality when their value is a bare number. */
const QUALITY_PARAM = /^(quality|q|res|resolution|height|h)$/i;

const EXTENSION = /\.[a-z0-9]{2,5}$/i;
const P_TOKEN = String.raw`(?<!\d)(\d{3,4})p(?:\d{2,3})?(?![a-z0-9])`;
const SIZE_TOKEN = String.raw`(?<!\d)(\d{3,4})x(\d{3,4})(?!\d)`;
const K_TOKEN = String.raw`(?<![a-z0-9])([248])k(?![a-z0-9])`;
const QUALITY_TOKEN = new RegExp(`${P_TOKEN}|${SIZE_TOKEN}|${K_TOKEN}`, "gi");
const K_HEIGHT: Record<string, number> = { "2": 1440, "4": 2160, "8": 4320 };

export const HEIGHT_LIMIT = { min: 100, max: 8640 } as const;

function validHeight(n: number): number | null {
  return Number.isInteger(n) && n >= HEIGHT_LIMIT.min && n <= HEIGHT_LIMIT.max ? n : null;
}

/** The last quality named in some text, such as "720p", "1280x720" or "4K". */
export function heightFromText(text: string): number | null {
  let height: number | null = null;
  for (const [, p, width, tall, k] of text.matchAll(QUALITY_TOKEN)) {
    // The short side names the quality, so portrait 720x1280 is 720p too.
    const n = p ? Number(p) : k ? (K_HEIGHT[k] ?? 0) : Math.min(Number(width), Number(tall));
    height = validHeight(n) ?? height;
  }
  return height;
}

/** What's left of a link's text without qualities, file sizes and punctuation. */
export function withoutQuality(text: string): string {
  return text
    .replace(QUALITY_TOKEN, "")
    .replace(/\d+(?:[.,]\d+)?\s*[kmg]i?b\b/gi, "")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()
    .toLowerCase();
}

/** Like `heightFromText`, for attributes where a bare "720" is a quality too. */
export function heightFromLabel(label: string | null | undefined): number | null {
  const text = label?.trim();
  if (!text) return null;
  return /^\d{3,4}$/.test(text) ? validHeight(Number(text)) : heightFromText(text);
}

function decodedPath(url: URL): string {
  try {
    return decodeURIComponent(url.pathname);
  } catch {
    return url.pathname;
  }
}

/** The quality named in a URL's path or query, if any. */
export function heightFromUrl(raw: string): number | null {
  if (!URL.canParse(raw)) return null;
  const url = new URL(raw);
  for (const [name, value] of url.searchParams) {
    if (QUALITY_PARAM.test(name)) {
      const height = heightFromLabel(value);
      if (height !== null) return height;
    }
  }
  return heightFromText(decodedPath(url));
}

/** Drops byte-range parameters, which would download only a piece of the file. */
export function withoutRange(raw: string): string {
  if (!URL.canParse(raw)) return raw;
  const url = new URL(raw);
  const names = [...url.searchParams]
    .filter(
      ([name, value]) =>
        (/^(bytestart|byteend)$/i.test(name) && /^\d+$/.test(value)) ||
        (/^(range|bytes)$/i.test(name) && /^\d+-\d*$/.test(value)),
    )
    .map(([name]) => name);
  if (names.length === 0) return raw;
  for (const name of names) url.searchParams.delete(name);
  return url.href;
}

function queryKey(url: URL, drop: (name: string, value: string) => boolean): string {
  return [...url.searchParams]
    .filter(([name, value]) => !drop(name, value))
    .map(([name, value]) => `${encodeURIComponent(name)}=${encodeURIComponent(value)}`)
    .sort()
    .join("&");
}

/**
 * Two URLs with the same key are the same file: fragment, http/https, query
 * order, tracking and signature parameters don't matter. Signatures are only
 * ignored when the path names a file; in `/download?token=abc` the token may
 * be the only thing that says which file it is.
 */
export function mediaKey(raw: string): string {
  if (!URL.canParse(raw)) return raw;
  const url = new URL(withoutRange(raw));
  const namesFile = EXTENSION.test(url.pathname);
  const query = queryKey(
    url,
    (name) => NOISE_PARAM.test(name) || (namesFile && SIGNATURE_PARAM.test(name)),
  );
  return `${url.host}${url.pathname}${query ? `?${query}` : ""}`;
}

/**
 * Two URLs with the same family are the same video in another quality or
 * container: `clip_360p.mp4`, `clip_720p.mp4` and `clip_720p.webm`.
 */
export function familyKey(raw: string): string {
  if (!URL.canParse(raw)) return raw;
  const url = new URL(withoutRange(raw));
  const namesFile = EXTENSION.test(url.pathname);
  let path = decodedPath(url).replace(EXTENSION, "");
  if (heightFromText(path) !== null) {
    path = path
      .replace(new RegExp(`[-_. ]?(?:${QUALITY_TOKEN.source})`, "gi"), "")
      // Bitrates differ along with the quality: clip_720p_2500k.mp4
      .replace(/[-_. ]\d{3,5}k(?:bps)?(?![a-z0-9])/gi, "");
  }
  const query = queryKey(
    url,
    (name, value) =>
      NOISE_PARAM.test(name) ||
      (namesFile && SIGNATURE_PARAM.test(name)) ||
      (QUALITY_PARAM.test(name) && heightFromLabel(value) !== null),
  );
  return `${url.host}${path}${query ? `?${query}` : ""}`;
}

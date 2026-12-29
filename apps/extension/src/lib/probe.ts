/**
 * Looks up a file's size without downloading it: a one-byte range request,
 * reading the total from Content-Range (or Content-Length when the server
 * ignores ranges). Needs host access to the file's site, which the optional
 * "all sites" permission grants.
 */
import { sizeFromHeaders } from "./detect";

const TIMEOUT_MS = 10_000;

type Fetch = (url: string, init: RequestInit) => Promise<Response>;

export async function probeSize(url: string, fetcher: Fetch = fetch): Promise<number | null> {
  const controller = new AbortController();
  const timer = setTimeout(() => {
    controller.abort();
  }, TIMEOUT_MS);
  try {
    const response = await fetcher(url, {
      headers: { Range: "bytes=0-0" },
      credentials: "include",
      signal: controller.signal,
    });
    if (!response.ok) return null;
    const headers = [...response.headers.entries()].map(([name, value]) => ({ name, value }));
    if (response.status === 206) {
      // Only Content-Range carries the total; Content-Length is the one byte.
      return response.headers.has("content-range") ? sizeFromHeaders(headers) : null;
    }
    // A 200 means the server ignored the range: Content-Length is the full size.
    return response.status === 200 ? sizeFromHeaders(headers) : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
    controller.abort(); // don't read the body
  }
}

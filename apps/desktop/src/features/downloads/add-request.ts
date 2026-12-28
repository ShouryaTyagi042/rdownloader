import type { AddDownloadRequest, ChecksumAlgorithm, HttpHeader } from "@rdownloader/shared";

export type StartMode = "now" | "queue" | "paused";

export interface HeaderRow {
  key: number;
  name: string;
  value: string;
}

export interface AddFormValues {
  url: string;
  filename: string;
  destinationDir: string;
  mode: StartMode;
  headers: HeaderRow[];
  checksumAlgorithm: ChecksumAlgorithm;
  checksumDigest: string;
  connections: string;
  speedLimitKib: string;
}

export const CHECKSUM_ALGORITHMS: readonly ChecksumAlgorithm[] = [
  "sha-256",
  "sha-1",
  "sha-512",
  "sha-384",
  "sha-224",
  "md5",
];

export function emptyForm(): AddFormValues {
  return {
    url: "",
    filename: "",
    destinationDir: "",
    mode: "queue",
    headers: [],
    checksumAlgorithm: "sha-256",
    checksumDigest: "",
    connections: "",
    speedLimitKib: "",
  };
}

/** Header names the backend keeps in memory only (mirrors `validation.rs`). */
export function isSensitiveHeader(name: string): boolean {
  const n = name.trim().toLowerCase();
  return (
    ["authorization", "proxy-authorization", "cookie"].includes(n) ||
    ["token", "secret", "auth", "api-key", "apikey", "session"].some((x) => n.includes(x))
  );
}

/**
 * Turns form input into a request. Only shapes the data: blank optional
 * fields are omitted and numbers parsed. The backend does the real
 * validation and its error is shown to the user.
 */
export function buildRequest(values: AddFormValues): AddDownloadRequest {
  const request: AddDownloadRequest = { url: values.url.trim() };
  const filename = values.filename.trim();
  if (filename) request.filename = filename;
  const destination = values.destinationDir.trim();
  if (destination) request.destinationDir = destination;

  const headers: HttpHeader[] = values.headers
    .map((h) => ({ name: h.name.trim(), value: h.value.trim() }))
    .filter((h) => h.name !== "");
  if (headers.length > 0) request.headers = headers;

  const digest = values.checksumDigest.trim();
  if (digest) request.checksum = { algorithm: values.checksumAlgorithm, digest };

  const connections = Number.parseInt(values.connections, 10);
  if (Number.isFinite(connections)) request.connections = connections;

  const kib = Number.parseFloat(values.speedLimitKib);
  if (Number.isFinite(kib) && kib > 0) request.speedLimitBps = Math.round(kib * 1024);

  switch (values.mode) {
    case "now":
      request.queuePosition = "front";
      break;
    case "queue":
      request.queuePosition = "back";
      break;
    case "paused":
      request.startPaused = true;
      break;
  }
  return request;
}

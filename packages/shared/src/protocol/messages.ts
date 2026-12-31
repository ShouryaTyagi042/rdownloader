/**
 * Native messaging protocol, extension side. Mirrors
 * `crates/rdownloader-protocol`; both are tested against
 * `fixtures/protocol/requests.json`.
 */
import { z } from "zod";

const id = z.string().regex(/^[A-Za-z0-9_-]{1,64}$/, "id must be 1–64 of A–Z a–z 0–9 - _");
const httpUrl = z
  .string()
  .max(8192)
  .refine((u) => /^\s*https?:\/\//i.test(u), "must be an http or https URL");
const fileName = z
  .string()
  .max(255)
  .refine((n) => !/[/\\]/.test(n) && n !== ".." && !/\p{Cc}/u.test(n), "plain file name");
const uuid = z
  .string()
  .regex(/^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/);

/** One plain folder name inside the app's default download folder. */
export const subfolderName = z.string().refine((n) => {
  const t = n.trim();
  return (
    t.length > 0 &&
    // Counted in code points, like the host's `chars().count()`.
    Array.from(t).length <= 100 &&
    !/[/\\]/.test(t) &&
    !t.startsWith(".") &&
    !/\p{Cc}/u.test(t)
  );
}, "one plain folder name of at most 100 characters");

export const addDownloadPayloadSchema = z.strictObject({
  url: httpUrl,
  filename: fileName.optional(),
  referrer: httpUrl.optional(),
  pageUrl: httpUrl.optional(),
  startPaused: z.boolean().optional(),
  subfolder: subfolderName.optional(),
});
export type AddDownloadPayload = z.infer<typeof addDownloadPayloadSchema>;

const downloadRef = z.strictObject({ downloadId: uuid });

export const requestSchema = z.discriminatedUnion("type", [
  z.strictObject({ id, type: z.literal("ping") }),
  z.strictObject({ id, type: z.literal("listDownloads") }),
  z.strictObject({ id, type: z.literal("subscribe") }),
  z.strictObject({ id, type: z.literal("addDownload"), payload: addDownloadPayloadSchema }),
  z.strictObject({
    id,
    type: z.literal("captureMedia"),
    payload: z.strictObject({ url: httpUrl, pageUrl: httpUrl.optional() }),
  }),
  z.strictObject({ id, type: z.literal("pause"), payload: downloadRef }),
  z.strictObject({ id, type: z.literal("resume"), payload: downloadRef }),
  z.strictObject({ id, type: z.literal("cancel"), payload: downloadRef }),
]);
export type NativeRequest = z.infer<typeof requestSchema>;
export type NativeRequestType = NativeRequest["type"];

/** The parts of a download the extension shows. Extra fields are allowed. */
export const bridgeTaskSchema = z.looseObject({
  id: z.string(),
  url: z.string(),
  filename: z.string().nullable(),
  status: z.enum([
    "queued",
    "extracting",
    "downloading",
    "processing",
    "completed",
    "paused",
    "failed",
    "cancelled",
  ]),
  downloadedBytes: z.number(),
  totalBytes: z.number().nullable(),
  speedBps: z.number().optional(),
  error: z.looseObject({ code: z.string(), message: z.string() }).optional(),
  /** Page the download came from. */
  pageUrl: z.string().optional(),
});
export type BridgeTask = z.infer<typeof bridgeTaskSchema>;

const progressSchema = z.looseObject({
  updates: z.array(
    z.looseObject({
      id: z.string(),
      downloadedBytes: z.number(),
      totalBytes: z.number().nullable(),
      speedBps: z.number(),
    }),
  ),
});

const errorBody = z.looseObject({ code: z.string(), message: z.string() });

export const hostMessageSchema = z.discriminatedUnion("type", [
  z.looseObject({ type: z.literal("result"), id: z.string(), payload: z.unknown() }),
  z.looseObject({ type: z.literal("error"), id: z.string().nullable(), error: errorBody }),
  z.looseObject({ type: z.literal("event"), event: z.string(), payload: z.unknown() }),
]);
export type HostMessage = z.infer<typeof hostMessageSchema>;

/** Typed views of the events the extension acts on. */
export const hostEventSchemas = {
  task: bridgeTaskSchema,
  progress: progressSchema,
  removed: z.looseObject({ id: z.string() }),
  connection: z.looseObject({ connected: z.boolean() }),
} as const;

/**
 * Messages between the popup / content script and the service worker.
 * Only the popup may start downloads or control them; content scripts may
 * only report what they found on the page. Web pages can't send anything:
 * the manifest declares no `externally_connectable`.
 */
import { subfolderName } from "@rdownloader/shared";
import { z } from "zod";

import { HEIGHT_LIMIT } from "@/lib/identity";
import { settingsSchema } from "@/lib/settings";
import { MAX_TITLE_CHARS } from "@/lib/title";

const url = z.string().max(8192);

const mediaKind = z.enum(["video", "audio", "image", "archive", "document", "stream"]);

export const contentMessageSchema = z.strictObject({
  type: z.literal("content.pageMedia"),
  pageUrl: url,
  items: z
    .array(
      z.strictObject({
        url,
        kind: mediaKind.optional(),
        height: z.number().int().min(HEIGHT_LIMIT.min).max(HEIGHT_LIMIT.max).optional(),
        /** Shared by items the page offers as qualities of one video. */
        group: url.optional(),
        title: z.string().max(MAX_TITLE_CHARS).optional(),
      }),
    )
    .max(500),
});
export type ContentMessage = z.infer<typeof contentMessageSchema>;

export const popupMessageSchema = z.discriminatedUnion("type", [
  z.strictObject({ type: z.literal("popup.scan"), tabId: z.number().int() }),
  z.strictObject({
    type: z.literal("popup.download"),
    tabId: z.number().int(),
    items: z
      .array(z.strictObject({ url, filename: z.string().max(255).optional() }))
      .min(1)
      .max(50),
  }),
  z.strictObject({
    type: z.literal("popup.control"),
    action: z.enum(["pause", "resume", "cancel"]),
    downloadId: z.string().max(64),
  }),
  z.strictObject({
    type: z.literal("popup.capture"),
    tabId: z.number().int(),
    url: url.optional(),
  }),
  z.strictObject({ type: z.literal("popup.detectionChanged") }),
  /** Scans every open http(s) tab (needs the "all sites" permission). */
  z.strictObject({ type: z.literal("popup.scanAll") }),
  /** Downloads items found across tabs, optionally into one new subfolder. */
  z.strictObject({
    type: z.literal("popup.downloadAll"),
    items: z
      .array(
        z.strictObject({ url, filename: z.string().max(255).optional(), tabId: z.number().int() }),
      )
      .min(1)
      .max(500),
    subfolder: subfolderName.optional(),
  }),
  z.strictObject({ type: z.literal("popup.settings"), settings: settingsSchema }),
  z.strictObject({ type: z.literal("popup.reconnect") }),
]);
export type PopupMessage = z.infer<typeof popupMessageSchema>;

export interface SenderInfo {
  id?: string | undefined;
  url?: string | undefined;
  tab?: { id?: number | undefined } | undefined;
}

export type Authorized =
  | { from: "popup"; message: PopupMessage }
  | { from: "content"; tabId: number; message: ContentMessage };

/**
 * Accepts a message only if it comes from this extension and matches the
 * schema for its sender: our popup page, or a content script in a tab.
 * Everything else is dropped.
 */
export function authorize(
  message: unknown,
  sender: SenderInfo,
  extensionId: string,
  popupUrl: string,
): Authorized | null {
  if (sender.id !== extensionId) return null;
  // Chrome sets `sender.url`; a content script can't claim our popup's URL.
  // The popup may be the toolbar popup (no tab) or opened in a tab.
  if (sender.url?.startsWith(popupUrl)) {
    const parsed = popupMessageSchema.safeParse(message);
    return parsed.success ? { from: "popup", message: parsed.data } : null;
  }
  const tabId = sender.tab?.id;
  if (tabId === undefined) return null;
  const parsed = contentMessageSchema.safeParse(message);
  return parsed.success ? { from: "content", tabId, message: parsed.data } : null;
}

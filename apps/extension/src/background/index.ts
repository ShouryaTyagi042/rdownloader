/**
 * Service worker: the only part of the extension that talks to the native
 * host. Popup and content scripts send it validated, sender-checked messages
 * (see `messages.ts`); web pages can't reach it at all.
 */
import { bridgeTaskSchema, hostEventSchemas, type BridgeTask } from "@rdownloader/shared";

import { fromPage, fromResponse, isHttpUrl } from "@/lib/detect";
import { groupMedia, nameFromTab, type MediaGroup } from "@/lib/groups";
import { mediaKey } from "@/lib/identity";
import { probeSize } from "@/lib/probe";
import {
  DEFAULT_SETTINGS,
  groupPasses,
  needsSize,
  parseSettings,
  type Settings,
} from "@/lib/settings";
import { addMedia, badgeText, clearTab, mediaFor, setSize, type TabMedia } from "@/lib/tab-media";
import type { PopupState, TabGroup } from "@/popup/state";

import { authorize, type ContentMessage, type PopupMessage } from "./messages";
import { HOST_NAME, NativeBridge, NativeError } from "./native-bridge";

const POPUP_URL = chrome.runtime.getURL("popup.html");
const MENU_ID = "rdownloader-download";
const CAPTURE_MENU_ID = "rdownloader-capture";
const ALL_URLS = { origins: ["<all_urls>"] };
const IDLE_DISCONNECT_MS = 60_000;
const PROBE_CONCURRENCY = 4;

let media: TabMedia = {};
/** Downloads started from this extension, for completion notifications. */
let ours = new Set<string>();
const downloads = new Map<string, BridgeTask>();
const popups = new Map<chrome.runtime.Port, number | null>();
let lastError: string | null = null;
let idleTimer: ReturnType<typeof setTimeout> | undefined;
let settings: Settings = DEFAULT_SETTINGS;
/** Files (by media key) whose size was (or is being) looked up, so each is probed once. */
const probed = new Set<string>();
const probeQueue: string[] = [];
let probing = 0;

const ready = Promise.all([
  chrome.storage.session.get(["media", "ours"]).then((stored) => {
    media = (stored.media as TabMedia | undefined) ?? {};
    ours = new Set((stored.ours as string[] | undefined) ?? []);
  }),
  chrome.storage.local.get("settings").then((stored) => {
    settings = parseSettings(stored.settings);
  }),
]).then(() => undefined);

const bridge = new NativeBridge(
  () => chrome.runtime.connectNative(HOST_NAME),
  () => chrome.runtime.lastError?.message,
  {
    onStatus: () => {
      broadcast();
    },
    onEvent: handleHostEvent,
  },
);

// ── host events ────────────────────────────────────────────────────────────

function handleHostEvent(event: string, payload: unknown): void {
  if (event === "task") {
    const task = bridgeTaskSchema.safeParse(payload);
    if (!task.success) return;
    const previous = downloads.get(task.data.id);
    downloads.set(task.data.id, task.data);
    if (
      task.data.status === "completed" &&
      previous?.status !== "completed" &&
      ours.has(task.data.id)
    ) {
      notify(`done-${task.data.id}`, "Download complete", task.data.filename ?? task.data.url);
    }
    if (task.data.status === "failed" && previous?.status !== "failed" && ours.has(task.data.id)) {
      notify(
        `failed-${task.data.id}`,
        "Download failed",
        task.data.error?.message ?? task.data.url,
      );
    }
  } else if (event === "progress") {
    const progress = hostEventSchemas.progress.safeParse(payload);
    if (!progress.success) return;
    for (const u of progress.data.updates) {
      const task = downloads.get(u.id);
      if (task) {
        downloads.set(u.id, {
          ...task,
          downloadedBytes: u.downloadedBytes,
          totalBytes: u.totalBytes ?? task.totalBytes,
          speedBps: u.speedBps,
        });
      }
    }
  } else if (event === "removed") {
    const removed = hostEventSchemas.removed.safeParse(payload);
    if (removed.success) downloads.delete(removed.data.id);
  }
  broadcast();
  scheduleIdleDisconnect();
}

function notify(id: string, title: string, message: string): void {
  void chrome.notifications.create(id, {
    type: "basic",
    iconUrl: chrome.runtime.getURL("icons/icon128.png"),
    title,
    message,
  });
}

// ── connection lifecycle ───────────────────────────────────────────────────

async function ensureConnected(): Promise<void> {
  if (!bridge.isOpen || bridge.connectionStatus !== "connected") {
    await bridge.open();
  }
  if (bridge.connectionStatus === "connected" && downloads.size === 0) {
    await refreshDownloads();
  }
}

async function refreshDownloads(): Promise<void> {
  try {
    const list = await bridge.listDownloads();
    if (!Array.isArray(list)) return;
    downloads.clear();
    for (const item of list) {
      const task = bridgeTaskSchema.safeParse(item);
      if (task.success) downloads.set(task.data.id, task.data);
    }
    broadcast();
  } catch {
    // Connection state is reported through the bridge status.
  }
}

/** Lets the service worker go idle when nothing needs the connection. */
function scheduleIdleDisconnect(): void {
  clearTimeout(idleTimer);
  idleTimer = setTimeout(() => {
    const tracking = [...ours].some((id) => {
      const s = downloads.get(id)?.status;
      return s === "queued" || s === "downloading" || s === "paused";
    });
    if (popups.size === 0 && !tracking) bridge.close();
  }, IDLE_DISCONNECT_MS);
}

// ── popup state ────────────────────────────────────────────────────────────

const keep = (g: MediaGroup) => groupPasses(g, settings);

async function stateFor(tabId: number | null): Promise<PopupState> {
  const detection = await chrome.permissions.contains(ALL_URLS);
  const tab = tabId === null ? undefined : await chrome.tabs.get(tabId).catch(() => undefined);
  return {
    status: bridge.connectionStatus,
    detection,
    settings,
    media:
      tabId === null ? [] : nameFromTab(groupMedia(mediaFor(media, tabId)), tab ?? {}).filter(keep),
    allTabs: await tabGroups(),
    downloads: [...downloads.values()],
    lastError,
  };
}

/** Shown media of every open tab, each video listed once (first tab wins). */
async function tabGroups(): Promise<TabGroup[]> {
  const tabs = await chrome.tabs.query({});
  const groups: TabGroup[] = [];
  const owner = new Map<string, TabGroup>();
  const urls = new Map<number, string | undefined>();
  const all = [];
  for (const tab of tabs) {
    if (tab.id === undefined) continue;
    const group: TabGroup = { tabId: tab.id, title: tab.title ?? tab.url ?? "Tab", media: [] };
    groups.push(group);
    urls.set(tab.id, tab.url);
    for (const m of mediaFor(media, tab.id)) {
      const key = mediaKey(m.url);
      if (!owner.has(key)) owner.set(key, group);
      all.push(m);
    }
  }
  // Grouping everything at once also joins qualities found in different tabs.
  for (const g of groupMedia(all)) owner.get(g.id)?.media.push(g);
  return groups
    .map((g) => ({
      ...g,
      media: nameFromTab(g.media, { title: g.title, url: urls.get(g.tabId) }).filter(keep),
    }))
    .filter((g) => g.media.length > 0);
}

function broadcast(): void {
  for (const [port, tabId] of popups) {
    void stateFor(tabId).then((state) => {
      try {
        port.postMessage(state);
      } catch {
        popups.delete(port);
      }
    });
  }
}

chrome.runtime.onConnect.addListener((port) => {
  if (
    port.name !== "popup" ||
    port.sender?.id !== chrome.runtime.id ||
    !port.sender.url?.startsWith(POPUP_URL)
  ) {
    port.disconnect();
    return;
  }
  popups.set(port, null);
  port.onMessage.addListener((message: unknown) => {
    const tabId = (message as { watchTab?: unknown } | null)?.watchTab;
    if (typeof tabId === "number" && Number.isInteger(tabId)) {
      popups.set(port, tabId);
      void ready.then(() => ensureConnected()).finally(broadcast);
    }
  });
  port.onDisconnect.addListener(() => {
    popups.delete(port);
    scheduleIdleDisconnect();
  });
});

// ── commands from popup and content scripts ────────────────────────────────

chrome.runtime.onMessage.addListener((message: unknown, sender, sendResponse) => {
  const authorized = authorize(message, sender, chrome.runtime.id, POPUP_URL);
  if (!authorized) return false;
  const work =
    authorized.from === "popup"
      ? handlePopup(authorized.message)
      : handleContent(authorized.tabId, authorized.message);
  work.then(
    (result) => {
      sendResponse({ ok: true, result });
    },
    (error: unknown) => {
      sendResponse({ ok: false, error: describe(error) });
    },
  );
  return true; // async response
});

async function handlePopup(message: PopupMessage): Promise<unknown> {
  await ready;
  switch (message.type) {
    case "popup.scan":
      await chrome.scripting.executeScript({
        target: { tabId: message.tabId },
        files: ["content.js"],
      });
      return null;
    case "popup.scanAll":
      return scanAllTabs();
    case "popup.download": {
      await ensureConnected();
      const pageUrl = await pageUrlOf(message.tabId);
      const results = [];
      for (const item of message.items) {
        results.push(await sendDownload(item.url, item.filename, pageUrl));
      }
      return results;
    }
    case "popup.downloadAll": {
      await ensureConnected();
      const pages = new Map<number, string | undefined>();
      const results = [];
      for (const item of message.items) {
        if (!pages.has(item.tabId)) pages.set(item.tabId, await pageUrlOf(item.tabId));
        results.push(
          await sendDownload(item.url, item.filename, pages.get(item.tabId), message.subfolder),
        );
      }
      return results;
    }
    case "popup.settings":
      settings = message.settings;
      await chrome.storage.local.set({ settings });
      refreshAllBadges();
      queueProbes();
      broadcast();
      return null;
    case "popup.capture": {
      await ensureConnected();
      const tab = await chrome.tabs.get(message.tabId).catch(() => undefined);
      const pageUrl = tab?.url && isHttpUrl(tab.url) ? tab.url : undefined;
      const url = message.url ?? pageUrl;
      if (!url || !isHttpUrl(url)) throw new Error("This page can't be opened in RDownloader.");
      return bridge.capture(url, pageUrl);
    }
    case "popup.control":
      await ensureConnected();
      return bridge.control(message.action, message.downloadId);
    case "popup.detectionChanged":
      await syncDetection();
      queueProbes();
      broadcast();
      return null;
    case "popup.reconnect":
      bridge.close();
      await ensureConnected();
      return bridge.connectionStatus;
  }
}

async function handleContent(tabId: number, message: ContentMessage): Promise<unknown> {
  await ready;
  const found = message.items.flatMap((item) => {
    const m = fromPage(item.url, item.kind, item);
    return m ? [m] : [];
  });
  updateMedia(addMedia(media, tabId, found), tabId);
  return found.length;
}

async function pageUrlOf(tabId: number): Promise<string | undefined> {
  const tab = await chrome.tabs.get(tabId).catch(() => undefined);
  return tab?.url && isHttpUrl(tab.url) ? tab.url : undefined;
}

/**
 * Injects the page scanner into every open http(s) tab. Chrome only lets us
 * script background tabs with the "all sites" permission. Tabs that can't be
 * scanned (discarded, chrome:// pages, the Web Store) are skipped.
 */
async function scanAllTabs(): Promise<{ scanned: number; skipped: number }> {
  if (!(await chrome.permissions.contains(ALL_URLS))) {
    throw new Error("Allow access to all sites to scan every open tab.");
  }
  const tabs = (await chrome.tabs.query({})).filter(
    (t): t is chrome.tabs.Tab & { id: number } =>
      t.id !== undefined && !t.discarded && t.url !== undefined && isHttpUrl(t.url),
  );
  const results = await Promise.allSettled(
    tabs.map((t) =>
      chrome.scripting.executeScript({ target: { tabId: t.id }, files: ["content.js"] }),
    ),
  );
  const scanned = results.filter((r) => r.status === "fulfilled").length;
  return { scanned, skipped: results.length - scanned };
}

async function sendDownload(
  url: string,
  filename: string | undefined,
  pageUrl: string | undefined,
  subfolder?: string,
) {
  try {
    const task = bridgeTaskSchema.parse(
      await bridge.addDownload({
        url,
        ...(filename ? { filename } : {}),
        ...(pageUrl ? { referrer: pageUrl, pageUrl } : {}),
        ...(subfolder ? { subfolder } : {}),
      }),
    );
    ours.add(task.id);
    downloads.set(task.id, task);
    await chrome.storage.session.set({ ours: [...ours] });
    lastError = null;
    broadcast();
    return { url, ok: true as const, id: task.id };
  } catch (error) {
    lastError = describe(error);
    broadcast();
    return { url, ok: false as const, error: lastError };
  }
}

function describe(error: unknown): string {
  if (error instanceof NativeError) {
    if (error.code === "HOST_MISSING") return "The RDownloader native host isn't installed.";
    return error.message;
  }
  return error instanceof Error ? error.message : String(error);
}

// ── context menu ───────────────────────────────────────────────────────────

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: MENU_ID,
    title: "Download with RDownloader",
    contexts: ["link", "video", "audio", "image"],
  });
  chrome.contextMenus.create({
    id: CAPTURE_MENU_ID,
    title: "Open in RDownloader Media Capture",
    contexts: ["page", "link", "video", "audio"],
  });
});

/** The title-based name the popup would use, if this file was detected in the tab. */
function knownName(url: string, tab: chrome.tabs.Tab | undefined): string | undefined {
  if (tab?.id === undefined) return undefined;
  const key = mediaKey(url);
  return (
    nameFromTab(groupMedia(mediaFor(media, tab.id)), tab)
      .flatMap((g) => g.variants)
      .find((m) => mediaKey(m.url) === key && m.title !== null)?.filename ?? undefined
  );
}

chrome.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === CAPTURE_MENU_ID) {
    const target = info.linkUrl ?? info.srcUrl ?? info.pageUrl;
    const page = info.pageUrl && isHttpUrl(info.pageUrl) ? info.pageUrl : undefined;
    if (!target || !isHttpUrl(target)) {
      notify(
        "unsupported",
        "Can't open this",
        "Only http and https pages can be opened in RDownloader.",
      );
      return;
    }
    void ready
      .then(() => ensureConnected())
      .then(() => bridge.capture(target, page))
      .catch((error: unknown) => {
        notify("capture-failed", "Couldn't open RDownloader", describe(error));
      });
    return;
  }
  if (info.menuItemId !== MENU_ID) return;
  const url = info.linkUrl ?? info.srcUrl;
  if (!url || !isHttpUrl(url)) {
    notify(
      "unsupported",
      "Can't download this",
      "Only http and https links can be sent to RDownloader.",
    );
    return;
  }
  const pageUrl = info.pageUrl && isHttpUrl(info.pageUrl) ? info.pageUrl : undefined;
  void ready
    .then(() => ensureConnected())
    .then(() => sendDownload(url, knownName(url, tab), pageUrl))
    .then((result) => {
      if (!result.ok) notify("send-failed", "Couldn't send to RDownloader", result.error);
    });
});

// ── network detection (optional permission) ────────────────────────────────

function onHeaders(details: chrome.webRequest.OnHeadersReceivedDetails): undefined {
  if (details.tabId < 0) return undefined;
  const found = fromResponse(details);
  if (found)
    void ready.then(() => {
      updateMedia(addMedia(media, details.tabId, [found]), details.tabId);
    });
  return undefined;
}

async function syncDetection(): Promise<void> {
  const granted = await chrome.permissions.contains(ALL_URLS);
  const listening = chrome.webRequest.onHeadersReceived.hasListener(onHeaders);
  if (granted && !listening) {
    chrome.webRequest.onHeadersReceived.addListener(
      onHeaders,
      {
        urls: ["<all_urls>"],
        types: ["media", "xmlhttprequest", "other", "object", "main_frame", "sub_frame"],
      },
      ["responseHeaders"],
    );
  } else if (!granted && listening) {
    chrome.webRequest.onHeadersReceived.removeListener(onHeaders);
  }
}

chrome.permissions.onAdded.addListener(() => void syncDetection().then(broadcast));
chrome.permissions.onRemoved.addListener(() => void syncDetection().then(broadcast));
void syncDetection();

// ── per-tab media and badge ────────────────────────────────────────────────

function updateMedia(next: TabMedia, tabId: number): void {
  if (next === media) return;
  media = next;
  void chrome.storage.session.set({ media });
  refreshBadge(tabId);
  queueProbes();
  broadcast();
}

function refreshBadge(tabId: number): void {
  void chrome.action
    .setBadgeText({ tabId, text: badgeText(media, tabId, keep) })
    .catch(() => undefined);
  void chrome.action.setBadgeBackgroundColor({ tabId, color: "#4f8cf0" }).catch(() => undefined);
}

function refreshAllBadges(): void {
  for (const key of Object.keys(media)) refreshBadge(Number(key));
}

// ── size lookups for the video filter ──────────────────────────────────────

/** Queues videos of unknown size, so the size filter can judge them. */
function queueProbes(): void {
  if (!settings.videoOnly) return;
  void chrome.permissions.contains(ALL_URLS).then((granted) => {
    if (!granted) return;
    for (const items of Object.values(media)) {
      for (const m of items) {
        const key = mediaKey(m.url);
        if (needsSize(m, settings) && !probed.has(key)) {
          probed.add(key);
          probeQueue.push(m.url);
        }
      }
    }
    pumpProbes();
  });
}

function pumpProbes(): void {
  while (probing < PROBE_CONCURRENCY && probeQueue.length > 0) {
    const url = probeQueue.shift();
    if (url === undefined) break;
    probing += 1;
    void probeSize(url)
      .then((size) => {
        if (size === null) return;
        const next = setSize(media, url, size);
        if (next === media) return;
        media = next;
        void chrome.storage.session.set({ media });
        refreshAllBadges();
        broadcast();
      })
      .finally(() => {
        probing -= 1;
        pumpProbes();
      });
  }
}

chrome.tabs.onRemoved.addListener((tabId) => {
  void ready.then(() => {
    media = clearTab(media, tabId);
    void chrome.storage.session.set({ media });
    broadcast();
  });
});

chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (change.status === "loading" && change.url) {
    void ready.then(() => {
      updateMedia(clearTab(media, tabId), tabId);
      void chrome.action.setBadgeText({ tabId, text: "" });
    });
  }
});

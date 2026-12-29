import { useEffect, useState } from "react";

import { Popup, type PopupActions } from "./Popup";
import type { PopupState } from "./state";

interface Response {
  ok: boolean;
  error?: string;
  result?: unknown;
}

async function send(message: unknown): Promise<unknown> {
  const response = await chrome.runtime.sendMessage<unknown, Response | undefined>(message);
  if (!response?.ok) throw new Error(response?.error ?? "The extension didn't respond.");
  return response.result;
}

export function App() {
  const [state, setState] = useState<PopupState | null>(null);
  const [tabId, setTabId] = useState<number | null>(null);

  useEffect(() => {
    const port = chrome.runtime.connect({ name: "popup" });
    port.onMessage.addListener((s: PopupState) => {
      setState(s);
    });
    // "All tabs" is the first view. Without access to all sites this is refused
    // and the view asks for it instead.
    void send({ type: "popup.scanAll" }).catch(() => undefined);
    void chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => {
      const id = tab?.id ?? null;
      setTabId(id);
      if (id !== null) {
        port.postMessage({ watchTab: id });
        // Opening the popup grants activeTab, so the page can be scanned now.
        void send({ type: "popup.scan", tabId: id }).catch(() => undefined);
      }
    });
    return () => {
      port.disconnect();
    };
  }, []);

  const actions: PopupActions = {
    scan: async () => {
      if (tabId !== null) await send({ type: "popup.scan", tabId });
    },
    download: async (items) => {
      if (tabId === null) return;
      const results = (await send({ type: "popup.download", tabId, items })) as {
        ok: boolean;
        error?: string;
      }[];
      const failed = results.filter((r) => !r.ok);
      if (failed.length > 0)
        throw new Error(failed[0]?.error ?? "Some downloads couldn't be sent.");
    },
    control: async (action, downloadId) => {
      await send({ type: "popup.control", action, downloadId });
    },
    enableDetection: async () => {
      // Must run in the popup: permission prompts need a user gesture here.
      const granted = await chrome.permissions.request({ origins: ["<all_urls>"] });
      if (granted) await send({ type: "popup.detectionChanged" });
    },
    capture: async (url) => {
      if (tabId === null) return;
      await send({ type: "popup.capture", tabId, ...(url ? { url } : {}) });
    },
    reconnect: async () => {
      await send({ type: "popup.reconnect" });
    },
    scanAll: async () => {
      await send({ type: "popup.scanAll" });
    },
    downloadAll: async (items, subfolder) => {
      const results = (await send({
        type: "popup.downloadAll",
        items,
        ...(subfolder ? { subfolder } : {}),
      })) as { ok: boolean; error?: string }[];
      const failed = results.filter((r) => !r.ok);
      if (failed.length > 0)
        throw new Error(
          `${String(failed.length)} of ${String(results.length)} couldn't be sent: ${failed[0]?.error ?? "unknown error"}`,
        );
    },
    saveSettings: async (settings) => {
      await send({ type: "popup.settings", settings });
    },
  };

  return <Popup state={state} actions={actions} />;
}

import {
  EVENTS,
  type AutomationStatus,
  type DownloadId,
  type DownloadTask,
  type EngineHealth,
  type ProgressEvent,
} from "@rdownloader/shared";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** Typed subscriptions to backend events. Each returns an unsubscribe function. */

export function onTaskChanged(handler: (task: DownloadTask) => void): Promise<UnlistenFn> {
  return listen<DownloadTask>(EVENTS.task, (event) => {
    handler(event.payload);
  });
}

export function onProgress(handler: (progress: ProgressEvent) => void): Promise<UnlistenFn> {
  return listen<ProgressEvent>(EVENTS.progress, (event) => {
    handler(event.payload);
  });
}

export function onEngineHealth(handler: (health: EngineHealth) => void): Promise<UnlistenFn> {
  return listen<EngineHealth>(EVENTS.engine, (event) => {
    handler(event.payload);
  });
}

export function onRemoved(handler: (id: DownloadId) => void): Promise<UnlistenFn> {
  return listen<DownloadId>(EVENTS.removed, (event) => {
    handler(event.payload);
  });
}

/** The library changed (payload: affected download id, or null for many). */
export function onLibraryChanged(handler: (id: DownloadId | null) => void): Promise<UnlistenFn> {
  return listen<DownloadId | null>(EVENTS.library, (event) => {
    handler(event.payload);
  });
}

/** Automation status: network, disk, bandwidth schedule, crash recovery. */
export function onAutomationStatus(
  handler: (status: AutomationStatus) => void,
): Promise<UnlistenFn> {
  return listen<AutomationStatus>(EVENTS.automation, (event) => {
    handler(event.payload);
  });
}

/** Something the browser extension sent, and the page it was found on. */
export interface CaptureRequest {
  url: string;
  pageUrl?: string;
}

/** Links sent from the browser extension to open in Media Capture. */
export function onCaptureRequest(handler: (request: CaptureRequest) => void): Promise<UnlistenFn> {
  return listen<CaptureRequest>(EVENTS.capture, (event) => {
    handler(event.payload);
  });
}

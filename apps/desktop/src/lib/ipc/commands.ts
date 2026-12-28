import {
  isIpcError,
  type AddDownloadRequest,
  type AppInfo,
  type DownloadId,
  type DownloadTask,
  type EngineHealth,
  type EngineSettings,
  type IpcError,
  type IpcErrorCode,
} from "@rdownloader/shared";
import { invoke } from "@tauri-apps/api/core";

/**
 * Typed wrappers around Tauri commands. Components and stores call these,
 * never `invoke` directly, so every command name and payload shape lives in
 * one place.
 */

/** Rejection type of every command wrapper: a real `Error` carrying the backend code. */
export class CommandError extends Error implements IpcError {
  readonly code: IpcErrorCode;

  constructor(error: IpcError) {
    super(error.message);
    this.name = "CommandError";
    this.code = error.code;
  }
}

/** Normalises anything a command can reject with into the backend error shape. */
export function toIpcError(error: unknown): IpcError {
  if (isIpcError(error)) return { code: error.code, message: error.message };
  const message = error instanceof Error ? error.message : String(error);
  return { code: "INTERNAL", message };
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new CommandError(toIpcError(error));
  }
}

export function getAppInfo(): Promise<AppInfo> {
  return call<AppInfo>("app_info");
}

export function listDownloads(): Promise<DownloadTask[]> {
  return call<DownloadTask[]>("list_downloads");
}

export function addDownload(request: AddDownloadRequest): Promise<DownloadTask> {
  return call<DownloadTask>("add_download", { request });
}

export function pauseDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("pause_download", { id });
}

export function resumeDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("resume_download", { id });
}

export function cancelDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("cancel_download", { id });
}

export function retryDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("retry_download", { id });
}

export function getEngineHealth(): Promise<EngineHealth> {
  return call<EngineHealth>("engine_health");
}

export function getEngineSettings(): Promise<EngineSettings> {
  return call<EngineSettings>("get_engine_settings");
}

export function updateEngineSettings(settings: EngineSettings): Promise<EngineSettings> {
  return call<EngineSettings>("update_engine_settings", { settings });
}

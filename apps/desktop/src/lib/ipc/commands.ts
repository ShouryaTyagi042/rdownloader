import { isIpcError, type AppInfo, type IpcError, type IpcErrorCode } from "@rdownloader/shared";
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

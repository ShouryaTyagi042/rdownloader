import type { IpcError } from "../generated/IpcError";
import type { IpcErrorCode } from "../generated/IpcErrorCode";

const CODES: readonly IpcErrorCode[] = ["DATABASE", "INVALID_STATE", "INTERNAL"];

/** Narrows a rejected Tauri `invoke` value to the backend's error shape. */
export function isIpcError(value: unknown): value is IpcError {
  if (typeof value !== "object" || value === null) return false;
  const { code, message } = value as Record<string, unknown>;
  return (
    typeof message === "string" && typeof code === "string" && CODES.includes(code as IpcErrorCode)
  );
}

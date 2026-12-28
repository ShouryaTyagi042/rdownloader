import type { IpcError } from "../generated/IpcError";
import type { IpcErrorCode } from "../generated/IpcErrorCode";

const CODES = [
  "DATABASE",
  "INVALID_STATE",
  "VALIDATION",
  "NOT_FOUND",
  "ENGINE_UNAVAILABLE",
  "ENGINE",
  "EXTRACTION",
  "DUPLICATE",
  "INTERNAL",
] as const satisfies readonly IpcErrorCode[];

type AssertNever<T extends never> = T;
/** Compile-time only: errors if an `IpcErrorCode` is missing above. */
export type IpcErrorCodeListIsExhaustive = AssertNever<
  Exclude<IpcErrorCode, (typeof CODES)[number]>
>;

/** Narrows a rejected Tauri `invoke` value to the backend's error shape. */
export function isIpcError(value: unknown): value is IpcError {
  if (typeof value !== "object" || value === null) return false;
  const { code, message } = value as Record<string, unknown>;
  return (
    typeof message === "string" &&
    typeof code === "string" &&
    (CODES as readonly string[]).includes(code)
  );
}

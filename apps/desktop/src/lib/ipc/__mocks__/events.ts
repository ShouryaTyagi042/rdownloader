/** Vitest manual mock for backend event subscriptions. See `src/test/backend.ts`. */
import { vi } from "vitest";

import type * as Actual from "../events";

export const onTaskChanged = vi.fn<typeof Actual.onTaskChanged>();
export const onProgress = vi.fn<typeof Actual.onProgress>();
export const onEngineHealth = vi.fn<typeof Actual.onEngineHealth>();
export const onRemoved = vi.fn<typeof Actual.onRemoved>();
export const onCaptureRequest = vi.fn<typeof Actual.onCaptureRequest>();
export const onLibraryChanged = vi.fn<typeof Actual.onLibraryChanged>();
export const onAutomationStatus = vi.fn<typeof Actual.onAutomationStatus>();

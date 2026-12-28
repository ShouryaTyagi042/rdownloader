/** Vitest manual mock for the native folder picker. */
import { vi } from "vitest";

import type * as Actual from "../dialog";

export const pickFolder = vi.fn<typeof Actual.pickFolder>();

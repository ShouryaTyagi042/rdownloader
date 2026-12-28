import { describe, expect, it } from "vitest";

import { isIpcError } from "./ipc-error";
import { TASK_STATUSES, isTaskStatus } from "./task-status";

describe("isTaskStatus", () => {
  it("accepts every known status", () => {
    for (const status of TASK_STATUSES) expect(isTaskStatus(status)).toBe(true);
  });

  it.each(["", "Downloading", "done", 3, null, undefined, {}])("rejects %p", (value) => {
    expect(isTaskStatus(value)).toBe(false);
  });
});

describe("isIpcError", () => {
  it("accepts the backend error shape", () => {
    expect(isIpcError({ code: "DATABASE", message: "locked" })).toBe(true);
  });

  it.each([
    "boom",
    null,
    { code: "DATABASE" },
    { code: "NOPE", message: "x" },
    { code: 1, message: "x" },
  ])("rejects %p", (value) => {
    expect(isIpcError(value)).toBe(false);
  });
});

import { describe, expect, it } from "vitest";

import { CommandError, toIpcError } from "./commands";

describe("toIpcError", () => {
  it("passes a backend error through unchanged", () => {
    const err = { code: "INVALID_STATE", message: "nope" } as const;
    expect(toIpcError(err)).toEqual(err);
  });

  it("wraps a thrown Error as INTERNAL", () => {
    expect(toIpcError(new Error("boom"))).toEqual({ code: "INTERNAL", message: "boom" });
  });

  it("wraps anything else as INTERNAL", () => {
    expect(toIpcError("plain string")).toEqual({ code: "INTERNAL", message: "plain string" });
  });

  it("reads the code back out of a CommandError", () => {
    const err = new CommandError({ code: "DATABASE", message: "locked" });
    expect(err).toBeInstanceOf(Error);
    expect(toIpcError(err)).toEqual({ code: "DATABASE", message: "locked" });
  });
});

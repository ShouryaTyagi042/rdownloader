import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { hostEventSchemas, hostMessageSchema, requestSchema } from "./messages";

interface Fixtures {
  valid: unknown[];
  invalid: { name: string; message: unknown }[];
}

const fixtures = JSON.parse(
  readFileSync(
    fileURLToPath(new URL("../../fixtures/protocol/requests.json", import.meta.url)),
    "utf8",
  ),
) as Fixtures;

describe("request schema (shared fixtures with Rust)", () => {
  it.each(fixtures.valid.map((m) => [JSON.stringify(m), m]))("accepts %s", (_, message) => {
    expect(requestSchema.safeParse(message).success).toBe(true);
  });

  it.each(fixtures.invalid.map((c) => [c.name, c.message]))("rejects %s", (_, message) => {
    expect(requestSchema.safeParse(message).success).toBe(false);
  });
});

describe("host message schema", () => {
  it("parses results, errors and events", () => {
    expect(hostMessageSchema.parse({ type: "result", id: "1", payload: { ok: true } }).type).toBe(
      "result",
    );
    expect(
      hostMessageSchema.parse({
        type: "error",
        id: null,
        error: { code: "APP_NOT_RUNNING", message: "x" },
      }).type,
    ).toBe("error");
    const event = hostMessageSchema.parse({
      type: "event",
      event: "connection",
      payload: { connected: true },
    });
    expect(
      event.type === "event" && hostEventSchemas.connection.parse(event.payload).connected,
    ).toBe(true);
  });

  it("rejects unknown message types", () => {
    expect(hostMessageSchema.safeParse({ type: "exec", cmd: "x" }).success).toBe(false);
  });

  it("validates task events", () => {
    const task = {
      id: "00000000-0000-4000-8000-000000000001",
      url: "https://e.com/a",
      filename: null,
      status: "downloading",
      downloadedBytes: 1,
      totalBytes: null,
      speedBps: 10,
      priority: 0,
    };
    expect(hostEventSchemas.task.safeParse(task).success).toBe(true);
    expect(hostEventSchemas.task.safeParse({ ...task, status: "hacked" }).success).toBe(false);
  });
});

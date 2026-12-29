import { describe, expect, it, vi } from "vitest";

import { probeSize } from "./probe";

const reply = (status: number, headers: Record<string, string>) =>
  vi.fn(() =>
    Promise.resolve(
      new Response(status === 206 || status === 200 ? "x" : null, { status, headers }),
    ),
  );

describe("probeSize", () => {
  it("reads the total from Content-Range with a one-byte range request", async () => {
    const f = reply(206, { "content-range": "bytes 0-0/73400320", "content-length": "1" });
    expect(await probeSize("https://e.com/v.mp4", f)).toBe(73400320);
    expect(f).toHaveBeenCalledWith(
      "https://e.com/v.mp4",
      expect.objectContaining({ headers: { Range: "bytes=0-0" } }),
    );
  });

  it("uses Content-Length when the server ignores ranges", async () => {
    expect(await probeSize("https://e.com/v.mp4", reply(200, { "content-length": "1234" }))).toBe(
      1234,
    );
  });

  it("doesn't mistake a partial reply's length for the size", async () => {
    expect(
      await probeSize("https://e.com/v.mp4", reply(206, { "content-length": "1" })),
    ).toBeNull();
  });

  it("gives up on errors", async () => {
    expect(await probeSize("https://e.com/v.mp4", reply(403, {}))).toBeNull();
    expect(
      await probeSize(
        "https://e.com/v.mp4",
        vi.fn(() => Promise.reject(new TypeError("cors"))),
      ),
    ).toBeNull();
  });
});

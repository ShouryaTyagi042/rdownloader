import { describe, expect, it } from "vitest";

import { buildRequest, emptyForm, isSensitiveHeader } from "./add-request";

describe("buildRequest", () => {
  it("sends only the URL and queue position for a minimal form", () => {
    expect(buildRequest({ ...emptyForm(), url: "  https://example.com/a  " })).toEqual({
      url: "https://example.com/a",
      queuePosition: "back",
    });
  });

  it("maps start modes", () => {
    const base = { ...emptyForm(), url: "https://x/y" };
    expect(buildRequest({ ...base, mode: "now" }).queuePosition).toBe("front");
    const paused = buildRequest({ ...base, mode: "paused" });
    expect(paused.startPaused).toBe(true);
    expect(paused.queuePosition).toBeUndefined();
  });

  it("includes every filled optional field", () => {
    const request = buildRequest({
      ...emptyForm(),
      url: "https://x/y",
      filename: " out.bin ",
      destinationDir: "/Users/me/Movies",
      headers: [
        { key: 1, name: "Referer", value: "https://x/" },
        { key: 2, name: "  ", value: "ignored" },
      ],
      checksumAlgorithm: "sha-1",
      checksumDigest: "abc",
      connections: "4",
      speedLimitKib: "512",
    });
    expect(request).toEqual({
      url: "https://x/y",
      filename: "out.bin",
      destinationDir: "/Users/me/Movies",
      headers: [{ name: "Referer", value: "https://x/" }],
      checksum: { algorithm: "sha-1", digest: "abc" },
      connections: 4,
      speedLimitBps: 512 * 1024,
      queuePosition: "back",
    });
  });

  it("ignores non-numeric and zero limits", () => {
    const request = buildRequest({
      ...emptyForm(),
      url: "https://x/y",
      connections: "lots",
      speedLimitKib: "0",
    });
    expect(request.connections).toBeUndefined();
    expect(request.speedLimitBps).toBeUndefined();
  });
});

describe("isSensitiveHeader", () => {
  it.each(["Authorization", "cookie", "X-Auth-Token", "X-API-Key", "Session-Id"])(
    "%s is sensitive",
    (name) => {
      expect(isSensitiveHeader(name)).toBe(true);
    },
  );

  it.each(["Referer", "User-Agent", "Accept"])("%s is not", (name) => {
    expect(isSensitiveHeader(name)).toBe(false);
  });
});

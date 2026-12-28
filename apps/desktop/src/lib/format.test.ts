import { describe, expect, it } from "vitest";

import { estimateSeconds, formatBytes, formatDuration, formatSpeed, progressRatio } from "./format";

describe("formatBytes", () => {
  it.each([
    [0, "0 B"],
    [512, "512 B"],
    [1536, "1.5 KB"],
    [10 * 1024 * 1024, "10.0 MB"],
    [150 * 1024 * 1024, "150 MB"],
    [3.2 * 1024 ** 3, "3.2 GB"],
  ])("%d → %s", (bytes, text) => {
    expect(formatBytes(bytes)).toBe(text);
  });

  it("handles invalid input", () => {
    expect(formatBytes(-1)).toBe("—");
    expect(formatBytes(Number.NaN)).toBe("—");
  });

  it("formats speed", () => {
    expect(formatSpeed(2048)).toBe("2.0 KB/s");
  });
});

describe("estimateSeconds", () => {
  it("divides remaining bytes by speed", () => {
    expect(estimateSeconds(250, 1000, 100)).toBe(8);
  });

  it.each([
    [0, null, 100],
    [0, 1000, 0],
    [1000, 1000, 100],
  ] as const)("is undefined for %p/%p at %p B/s", (done, total, speed) => {
    expect(estimateSeconds(done, total, speed)).toBeUndefined();
  });
});

describe("formatDuration", () => {
  it.each([
    [5, "5s"],
    [75, "1m 15s"],
    [3700, "1h 1m"],
    [90000, "1d 1h"],
  ])("%d → %s", (seconds, text) => {
    expect(formatDuration(seconds)).toBe(text);
  });
});

describe("progressRatio", () => {
  it("clamps to [0, 1]", () => {
    expect(progressRatio(50, 100)).toBe(0.5);
    expect(progressRatio(150, 100)).toBe(1);
  });

  it("is undefined when the size is unknown", () => {
    expect(progressRatio(10, null)).toBeUndefined();
    expect(progressRatio(10, 0)).toBeUndefined();
  });
});

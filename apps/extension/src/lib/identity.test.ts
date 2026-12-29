import { describe, expect, it } from "vitest";

import {
  familyKey,
  heightFromLabel,
  heightFromText,
  heightFromUrl,
  mediaKey,
  withoutQuality,
  withoutRange,
} from "./identity";

describe("heights", () => {
  it.each([
    ["https://e.com/clip_720p.mp4", 720],
    ["https://e.com/clip-1080p60.mp4", 1080],
    ["https://e.com/360p/clip.mp4", 360],
    ["https://e.com/v/1280x720/clip.mp4", 720],
    ["https://e.com/v/720x1280/portrait.mp4", 720],
    ["https://e.com/clip.4k.mp4", 2160],
    ["https://e.com/get.mp4?id=5&quality=480", 480],
    ["https://e.com/clip.mp4", null],
    // Bare numbers are usually not a quality.
    ["https://e.com/lesson-360.mp4", null],
  ])("%s → %s", (url, height) => {
    expect(heightFromUrl(url)).toBe(height);
  });

  it("reads labels", () => {
    expect(heightFromLabel("720")).toBe(720);
    expect(heightFromLabel("HD 1080p")).toBe(1080);
    expect(heightFromLabel("Lesson 720")).toBeNull();
    expect(heightFromText("720")).toBeNull();
  });
});

describe("mediaKey", () => {
  const key = mediaKey("https://e.com/a.mp4?id=1");
  it.each([
    "https://e.com/a.mp4?id=1#t=30",
    "http://e.com/a.mp4?id=1",
    "https://e.com/a.mp4?utm_source=x&id=1",
    "https://e.com/a.mp4?id=1&token=abc&expires=99",
    "https://e.com/a.mp4?id=1&bytestart=0&byteend=100",
  ])("treats %s as the same file", (url) => {
    expect(mediaKey(url)).toBe(key);
  });

  it("keeps parameters that say which file it is", () => {
    expect(mediaKey("https://e.com/a.mp4?id=2")).not.toBe(key);
    expect(mediaKey("https://e.com/download?token=a")).not.toBe(
      mediaKey("https://e.com/download?token=b"),
    );
  });
});

describe("familyKey", () => {
  it("matches qualities and containers of one video", () => {
    const keys = [
      "https://e.com/clip_360p_800k.mp4",
      "https://e.com/clip_720p_2500k.mp4",
      "https://e.com/clip.webm",
    ].map(familyKey);
    expect(new Set(keys).size).toBe(1);
  });

  it("keeps different videos apart", () => {
    expect(familyKey("https://e.com/lesson-360.mp4")).not.toBe(
      familyKey("https://e.com/lesson-720.mp4"),
    );
    expect(familyKey("https://e.com/a_360p.mp4")).not.toBe(familyKey("https://e.com/b_360p.mp4"));
  });
});

it("drops byte ranges but leaves other URLs untouched", () => {
  expect(withoutRange("https://e.com/v?id=1&range=0-99")).toBe("https://e.com/v?id=1");
  expect(withoutRange("https://e.com/v?range=7d&x=a%20b")).toBe("https://e.com/v?range=7d&x=a%20b");
});

it("compares link texts without quality and size", () => {
  expect(withoutQuality("720p (20 MB)")).toBe("");
  expect(withoutQuality("Lesson 2 – 1080p")).toBe("lesson 2");
});

import { describe, expect, it } from "vitest";

import { fromPage, fromResponse } from "./detect";
import {
  DEFAULT_SETTINGS,
  defaultBatchFolder,
  groupPasses,
  needsSize,
  parseSettings,
  passes,
} from "./settings";

const MB = 1024 * 1024;
const on = { ...DEFAULT_SETTINGS, videoOnly: true };

function page(url: string) {
  const m = fromPage(url);
  if (!m) throw new Error(`not media: ${url}`);
  return m;
}

const video = (size: number | null) => ({ ...page("https://e.com/v.mp4"), sizeBytes: size });

describe("settings", () => {
  it("defaults to showing everything, with a 50 MB minimum ready", () => {
    expect(DEFAULT_SETTINGS).toEqual({
      videoOnly: false,
      minVideoMB: 50,
      quality: 360,
      subfolder: false,
    });
    expect(parseSettings(undefined)).toEqual(DEFAULT_SETTINGS);
    expect(parseSettings({ videoOnly: true })).toEqual(on);
    expect(parseSettings({ videoOnly: "yes", minVideoMB: -1 })).toEqual(DEFAULT_SETTINGS);
  });

  it("keeps everything when the filter is off", () => {
    expect(passes(page("https://e.com/a.pdf"), DEFAULT_SETTINGS)).toBe(true);
    expect(passes(video(null), DEFAULT_SETTINGS)).toBe(true);
  });

  it("keeps only videos at or above the minimum when on", () => {
    expect(passes(video(50 * MB), on)).toBe(true);
    expect(passes(video(50 * MB - 1), on)).toBe(false);
    expect(passes(video(null), on)).toBe(false);
    expect(passes(page("https://e.com/a.zip"), on)).toBe(false);
    expect(passes(page("https://e.com/song.mp3"), on)).toBe(false);
    const big = fromResponse({
      url: "https://e.com/x.pdf",
      type: "other",
      responseHeaders: [{ name: "content-length", value: String(900 * MB) }],
    });
    expect(big && passes(big, on)).toBe(false);
  });

  it("keeps all qualities of a video when one is big enough", () => {
    expect(groupPasses({ variants: [video(80 * MB), video(20 * MB)] }, on)).toBe(true);
    expect(groupPasses({ variants: [video(30 * MB), video(null)] }, on)).toBe(false);
  });

  it("keeps streams, which have no single size", () => {
    expect(passes(page("https://e.com/live.m3u8"), on)).toBe(true);
  });

  it("asks for a size only for videos of unknown size with the filter on", () => {
    expect(needsSize(video(null), on)).toBe(true);
    expect(needsSize(video(10), on)).toBe(false);
    expect(needsSize(video(null), DEFAULT_SETTINGS)).toBe(false);
  });

  it("names a batch folder after the date and time", () => {
    expect(defaultBatchFolder(new Date(2026, 11, 29, 9, 5))).toBe("Tabs 2026-12-29 09.05");
  });
});

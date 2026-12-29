import { describe, expect, it } from "vitest";

import { fromPage, fromResponse, type DetectedMedia } from "./detect";
import { MAX_PER_TAB, addMedia, badgeText, clearTab, mediaFor, setSize } from "./tab-media";

function page(url: string): DetectedMedia {
  const m = fromPage(url);
  if (!m) throw new Error(`not media: ${url}`);
  return m;
}

describe("tab media", () => {
  it("adds, de-duplicates and counts per tab", () => {
    let s = addMedia({}, 1, [
      page("https://e.com/a.mp4"),
      page("https://e.com/a.mp4"),
      page("https://e.com/b.zip"),
    ]);
    s = addMedia(s, 2, [page("https://e.com/c.mp3")]);
    expect(mediaFor(s, 1)).toHaveLength(2);
    expect(badgeText(s, 1)).toBe("2");
    expect(badgeText(s, 3)).toBe("");
  });

  it("refines a page hint with network details", () => {
    const network = fromResponse({
      url: "https://e.com/a.mp4",
      type: "media",
      responseHeaders: [
        { name: "content-type", value: "video/mp4" },
        { name: "content-length", value: "9999999" },
      ],
    });
    if (!network) throw new Error("expected media");
    const s = addMedia(addMedia({}, 1, [page("https://e.com/a.mp4")]), 1, [network]);
    expect(mediaFor(s, 1)[0]).toMatchObject({ source: "network", sizeBytes: 9999999 });
  });

  it("keeps one entry per file, with the newest signature and the page's quality", () => {
    const hinted = fromPage("https://e.com/a.mp4?token=1", "video", { height: 480, group: "g" });
    if (!hinted) throw new Error("expected media");
    let s = addMedia({}, 1, [hinted]);
    s = setSize(s, "https://e.com/a.mp4?token=1", 77);
    s = addMedia(s, 1, [page("https://e.com/a.mp4?token=2#t=5")]);
    expect(mediaFor(s, 1)).toEqual([
      { ...hinted, url: "https://e.com/a.mp4?token=2#t=5", sizeBytes: 77 },
    ]);
  });

  it("counts a video in several qualities once on the badge", () => {
    const s = addMedia({}, 1, [page("https://e.com/a_360p.mp4"), page("https://e.com/a_720p.mp4")]);
    expect(badgeText(s, 1)).toBe("1");
  });

  it("returns the same object when nothing changes", () => {
    const s = addMedia({}, 1, [page("https://e.com/a.mp4")]);
    expect(addMedia(s, 1, [page("https://e.com/a.mp4")])).toBe(s);
  });

  it("doesn't count streams in the badge", () => {
    const s = addMedia({}, 1, [page("https://e.com/live.m3u8")]);
    expect(badgeText(s, 1)).toBe("");
  });

  it("caps items per tab and clears tabs", () => {
    const many = Array.from({ length: MAX_PER_TAB + 20 }, (_, i) =>
      page(`https://e.com/${String(i)}.mp4`),
    );
    const s = addMedia({}, 1, many);
    expect(mediaFor(s, 1)).toHaveLength(MAX_PER_TAB);
    expect(badgeText(s, 1)).toBe("99+");
    expect(mediaFor(clearTab(s, 1), 1)).toHaveLength(0);
  });

  it("records a looked-up size on every tab with that URL", () => {
    let s = addMedia({}, 1, [page("https://e.com/a.mp4"), page("https://e.com/b.mp4")]);
    s = addMedia(s, 2, [page("https://e.com/a.mp4")]);
    const next = setSize(s, "https://e.com/a.mp4", 99);
    expect(mediaFor(next, 1)[0]?.sizeBytes).toBe(99);
    expect(mediaFor(next, 1)[1]?.sizeBytes).toBeNull();
    expect(mediaFor(next, 2)[0]?.sizeBytes).toBe(99);
    expect(setSize(next, "https://e.com/missing.mp4", 1)).toBe(next);
  });

  it("counts only items that pass the filter on the badge", () => {
    const s = addMedia({}, 1, [page("https://e.com/a.mp4"), page("https://e.com/b.zip")]);
    expect(badgeText(s, 1, (g) => g.variants[0]?.kind === "video")).toBe("1");
  });
});

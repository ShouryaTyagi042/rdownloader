import { describe, expect, it } from "vitest";

import { classify, fileNameFromUrl, fromPage, fromResponse, sizeFromHeaders } from "./detect";

describe("classify", () => {
  it.each([
    ["https://e.com/a.mp4", "video"],
    ["https://e.com/a.WEBM?x=1", "video"],
    ["https://e.com/song.mp3", "audio"],
    ["https://e.com/s.m4a", "audio"],
    ["https://e.com/s.wav", "audio"],
    ["https://e.com/s.flac", "audio"],
    ["https://e.com/a.zip", "archive"],
    ["https://e.com/paper.pdf", "document"],
    ["https://e.com/p.jpeg", "image"],
    ["https://e.com/live.m3u8", "stream"],
    ["https://e.com/manifest.mpd", "stream"],
  ])("%s → %s", (url, kind) => {
    expect(classify(url)).toBe(kind);
  });

  it("falls back to Content-Type", () => {
    expect(classify("https://e.com/stream?id=1", "video/mp4")).toBe("video");
    expect(classify("https://e.com/x", "application/vnd.apple.mpegurl")).toBe("stream");
    expect(classify("https://e.com/x", "text/html")).toBeNull();
  });

  it("ignores non-http URLs", () => {
    expect(classify("blob:https://e.com/1234")).toBeNull();
    expect(classify("data:video/mp4;base64,AAAA")).toBeNull();
    expect(classify("file:///etc/a.mp4")).toBeNull();
  });
});

describe("fromResponse", () => {
  const headers = (type: string, length?: string) => [
    { name: "Content-Type", value: type },
    ...(length ? [{ name: "Content-Length", value: length }] : []),
  ];

  it("detects large media responses", () => {
    const media = fromResponse({
      url: "https://cdn.e.com/v/clip.mp4",
      type: "media",
      statusCode: 206,
      responseHeaders: [
        { name: "content-type", value: "video/mp4" },
        { name: "content-range", value: "bytes 0-1023/52428800" },
      ],
    });
    expect(media).toMatchObject({
      kind: "video",
      sizeBytes: 52428800,
      filename: "clip.mp4",
      downloadable: true,
    });
  });

  it("skips small responses, images, errors and stream segments", () => {
    expect(
      fromResponse({
        url: "https://e.com/a.mp4",
        type: "media",
        responseHeaders: headers("video/mp4", "1000"),
      }),
    ).toBeNull();
    expect(
      fromResponse({
        url: "https://e.com/a.png",
        type: "image",
        responseHeaders: headers("image/png", "999999"),
      }),
    ).toBeNull();
    expect(fromResponse({ url: "https://e.com/a.mp4", type: "media", statusCode: 404 })).toBeNull();
    expect(
      fromResponse({
        url: "https://e.com/seg1",
        type: "xmlhttprequest",
        responseHeaders: headers("video/mp2t", "999999"),
      }),
    ).toBeNull();
  });

  it("keeps streams of any size but marks them not downloadable", () => {
    const m = fromResponse({
      url: "https://e.com/live.m3u8",
      type: "xmlhttprequest",
      responseHeaders: headers("application/x-mpegURL", "300"),
    });
    expect(m).toMatchObject({ kind: "stream", downloadable: false });
  });
});

describe("helpers", () => {
  it("reads sizes from Content-Range or Content-Length", () => {
    expect(sizeFromHeaders([{ name: "Content-Length", value: "42" }])).toBe(42);
    expect(sizeFromHeaders([{ name: "Content-Range", value: "bytes 0-9/100" }])).toBe(100);
    expect(sizeFromHeaders([])).toBeNull();
  });

  it("derives safe file names", () => {
    expect(fileNameFromUrl("https://e.com/a/My%20Song.mp3?x=1")).toBe("My Song.mp3");
    expect(fileNameFromUrl("https://e.com/")).toBeNull();
    expect(fileNameFromUrl("https://e.com/a/..%2Fevil")).toBeNull();
  });

  it("builds page hints", () => {
    expect(fromPage("https://e.com/v?id=1", "video")).toMatchObject({
      kind: "video",
      source: "page",
    });
    expect(fromPage("https://e.com/page.html")).toBeNull();
    expect(fromPage("javascript:alert(1)", "video")).toBeNull();
  });
});

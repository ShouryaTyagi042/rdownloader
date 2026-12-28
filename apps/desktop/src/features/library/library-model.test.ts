import { describe, expect, it } from "vitest";

import { makeLibraryItem } from "@/test/backend";

import { facts, formatLabel, resolutionLabel, thumbnailUrl } from "./library-model";

describe("library model", () => {
  it("summarises duration, resolution, format and size", () => {
    expect(facts(makeLibraryItem())).toBe("9m 56s · 1080p · MP4 · 324 MB");
    expect(
      facts(
        makeLibraryItem({
          duration: null,
          width: null,
          height: null,
          filename: "notes.pdf",
          sizeBytes: 2048,
        }),
      ),
    ).toBe("PDF · 2.0 KB");
  });

  it("names common resolutions and falls back to dimensions", () => {
    expect(resolutionLabel(3840, 2160)).toBe("4K");
    expect(resolutionLabel(1080, 1920)).toBe("1080p");
    expect(resolutionLabel(640, 360)).toBe("640×360");
    expect(resolutionLabel(null, 360)).toBeNull();
  });

  it("uses the container when the file has no extension", () => {
    expect(formatLabel({ filename: "stream", container: "matroska,webm" })).toBe("MATROSKA");
  });

  it("builds id-only thumbnail URLs per platform", () => {
    const item = { id: "abc", updatedAt: "2026-12-28T10:00:05Z" };
    expect(thumbnailUrl(item, false)).toBe("thumb://localhost/abc.jpg?v=2026-12-28T10%3A00%3A05Z");
    expect(thumbnailUrl(item, true)).toBe(
      "http://thumb.localhost/abc.jpg?v=2026-12-28T10%3A00%3A05Z",
    );
  });
});

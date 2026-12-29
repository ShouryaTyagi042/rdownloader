import { describe, expect, it } from "vitest";

import { cleanPageTitle, fileNameFromTitle, saysNothing, siteNamesOf, usefulTitle } from "./title";

const mp4 = { url: "https://e.com/360.mp4", contentType: null };

describe("fileNameFromTitle", () => {
  it("makes a safe name and keeps the file's type", () => {
    expect(fileNameFromTitle('What/why: "it"?', mp4)).toBe("What - why - it.mp4");
    expect(fileNameFromTitle("../../etc", mp4)).toBe("etc.mp4");
    expect(fileNameFromTitle("a\u202egpj\nb", mp4)).toBe("agpj b.mp4");
    expect(fileNameFromTitle("Clip", { url: "https://e.com/v", contentType: "video/webm" })).toBe(
      "Clip.webm",
    );
  });

  it("gives up without a known type or any usable character", () => {
    expect(fileNameFromTitle("Clip", { url: "https://e.com/v", contentType: null })).toBeNull();
    expect(fileNameFromTitle("???", mp4)).toBeNull();
  });

  it("stays under the 255-byte limit without splitting characters", () => {
    const name = fileNameFromTitle("🎬".repeat(150), mp4) ?? "";
    expect(new TextEncoder().encode(name).length).toBeLessThanOrEqual(255);
    expect(name).toBe(`${"🎬".repeat(50)}.mp4`);
  });
});

it("recognises names that say nothing", () => {
  for (const n of ["360.mp4", "video_720p.mp4", "9f8a7b6c5d4e.mp4", "Download 1080p", ""]) {
    expect(saysNothing(n), n).toBe(true);
  }
  for (const n of ["lecture.mp4", "Annual Report", "日本の動画"]) {
    expect(saysNothing(n), n).toBe(false);
  }
  expect(usefulTitle("720p")).toBeNull();
  expect(usefulTitle("  My \n film ")).toBe("My film");
});

it("removes counters and site names from page titles", () => {
  const names = siteNamesOf("www.example.com");
  expect(cleanPageTitle("(3) A - B | Example", names)).toBe("A - B");
  expect(cleanPageTitle("A - B", names)).toBe("A - B");
  expect(cleanPageTitle("Example", names)).toBe("Example");
});

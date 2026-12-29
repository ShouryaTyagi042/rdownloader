import { describe, expect, it } from "vitest";

import { fromPage, type DetectedMedia, type PageHints } from "./detect";
import { chooseVariant, groupMedia, nameFromTab, variantLabels, type MediaGroup } from "./groups";

function item(url: string, hints?: PageHints, sizeBytes: number | null = null): DetectedMedia {
  const m = fromPage(url, undefined, hints);
  if (!m) throw new Error(`not media: ${url}`);
  return { ...m, sizeBytes };
}

function only(groups: MediaGroup[]): MediaGroup {
  const [group] = groups;
  if (!group || groups.length !== 1) throw new Error(`expected 1 group: ${String(groups.length)}`);
  return group;
}

const heights = (g: MediaGroup) => g.variants.map((m) => m.height);

describe("groupMedia", () => {
  it("groups qualities named in URLs, best first", () => {
    const g = only(
      groupMedia([
        item("https://e.com/c_360p.mp4"),
        item("https://e.com/c_1080p.mp4"),
        item("https://e.com/c_720p.mp4"),
      ]),
    );
    expect(heights(g)).toEqual([1080, 720, 360]);
  });

  it("groups what the page offers as one video, whatever the URLs", () => {
    const g = only(
      groupMedia([
        item("https://e.com/x.mp4", { height: 360, group: "v" }),
        item("https://e.com/y.mp4", { height: 720, group: "v" }),
      ]),
    );
    expect(heights(g)).toEqual([720, 360]);
  });

  it("joins groups once an item connects them", () => {
    const g = only(
      groupMedia([
        item("https://e.com/a_360p.mp4"),
        item("https://e.com/b_720p.mp4", { group: "v" }),
        item("https://e.com/a_1080p.mp4", { group: "v" }),
      ]),
    );
    expect(heights(g)).toEqual([1080, 720, 360]);
    expect(g.id).toBe("e.com/a_360p.mp4");
  });

  it("drops the same file served by another host", () => {
    const size = 5_000_000;
    const same = [
      item("https://cdn1.e.com/a.mp4", {}, size),
      item("https://cdn2.e.com/a.mp4", {}, size),
    ];
    expect(only(groupMedia(same)).variants).toHaveLength(1);
    const other = [item("https://cdn1.e.com/a.mp4", {}, size), item("https://cdn2.e.com/a.mp4")];
    expect(groupMedia(other)).toHaveLength(2);
  });

  it("keeps different videos, kinds and streams apart", () => {
    expect(
      groupMedia([
        item("https://e.com/a.mp4"),
        item("https://e.com/b.mp4"),
        item("https://e.com/a.m3u8"),
        item("https://e.com/a.pdf"),
      ]),
    ).toHaveLength(4);
  });
});

describe("names", () => {
  const names = (g: MediaGroup) => g.variants.map((m) => m.filename);

  it("names every quality after the video's title", () => {
    const g = only(
      groupMedia([
        item("https://e.com/a/360.mp4", { height: 360, group: "v", title: "My: video" }),
        item("https://e.com/b/720.mp4", { height: 720, group: "v" }),
      ]),
    );
    expect(names(g)).toEqual(["My - video.mp4", "My - video.mp4"]);
  });

  it("uses the tab's title only for a single video with a meaningless name", () => {
    const tab = { title: "(2) Sample lecture - Example", url: "https://www.example.com/v/1" };
    const nameOf = (...urls: string[]) =>
      nameFromTab(groupMedia(urls.map((u) => item(u))), tab).flatMap(names);
    expect(nameOf("https://e.com/360.mp4")).toEqual(["Sample lecture.mp4"]);
    expect(nameOf("https://e.com/intro-to-rust.mp4")).toEqual(["intro-to-rust.mp4"]);
    expect(nameOf("https://e.com/1.mp4", "https://e.com/2.mp4")).toEqual(["1.mp4", "2.mp4"]);
  });
});

describe("chooseVariant", () => {
  const group = only(
    groupMedia(["480p", "720p", "1080p"].map((q) => item(`https://e.com/c_${q}.mp4`))),
  );

  it("takes the preferred quality, else the next lower, else the lowest", () => {
    expect(chooseVariant(group, 720)?.height).toBe(720);
    expect(chooseVariant(group, 1440)?.height).toBe(1080);
    expect(chooseVariant(group, 360)?.height).toBe(480);
    expect(chooseVariant(group, "best")?.height).toBe(1080);
  });

  it("respects a quality picked by hand", () => {
    expect(chooseVariant(group, 360, "e.com/c_1080p.mp4")?.height).toBe(1080);
    expect(chooseVariant(group, 360, "e.com/gone.mp4")?.height).toBe(480);
  });
});

it("labels variants so they can be told apart", () => {
  const label = (...urls: string[]) => variantLabels(urls.map((u) => item(u)));
  expect(label("https://e.com/c_720p.mp4", "https://e.com/c_360p.mp4")).toEqual(["720p", "360p"]);
  expect(label("https://e.com/c_720p.mp4", "https://e.com/c_720p.webm")).toEqual([
    "720p MP4",
    "720p WEBM",
  ]);
  expect(label("https://e.com/c.mp4", "https://e.com/c.webm")).toEqual(["MP4", "WEBM"]);
});

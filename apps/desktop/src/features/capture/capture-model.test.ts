import type { MediaExtractionResult, MediaFormat } from "@rdownloader/shared";
import { describe, expect, it } from "vitest";

import {
  audioSelection,
  bestAudio,
  codecName,
  hasAudio,
  mediaInfo,
  qualityOptions,
  splitSubtitles,
} from "./capture-model";

function fmt(overrides: Partial<MediaFormat>): MediaFormat {
  return {
    id: "x",
    kind: "muxed",
    ext: "mp4",
    width: null,
    height: null,
    fps: null,
    vcodec: null,
    acodec: null,
    tbr: null,
    filesize: null,
    filesizeIsEstimate: true,
    note: null,
    ...overrides,
  };
}

function result(formats: MediaFormat[]): MediaExtractionResult {
  return {
    title: "Talk",
    thumbnail: "https://i.example/t.jpg",
    duration: 120,
    webpageUrl: "https://v.example/1",
    extractor: "Example",
    uploader: null,
    formats,
    subtitles: [
      { language: "en", name: "English", automatic: false },
      { language: "fr", name: null, automatic: true },
    ],
    playlist: null,
  };
}

const youtubeLike = result([
  fmt({
    id: "140",
    kind: "audioOnly",
    ext: "m4a",
    acodec: "mp4a.40.2",
    tbr: 128,
    filesize: 2_000_000,
    filesizeIsEstimate: false,
  }),
  fmt({ id: "251", kind: "audioOnly", ext: "webm", acodec: "opus", tbr: 120 }),
  fmt({
    id: "18",
    kind: "muxed",
    height: 360,
    width: 640,
    vcodec: "avc1.42001E",
    acodec: "mp4a",
    tbr: 500,
  }),
  fmt({
    id: "137",
    kind: "videoOnly",
    height: 1080,
    width: 1920,
    vcodec: "avc1.640028",
    tbr: 3000,
    filesize: 50_000_000,
    filesizeIsEstimate: false,
  }),
  fmt({ id: "248", kind: "videoOnly", height: 1080, vcodec: "vp9", tbr: 2500 }),
  fmt({ id: "299", kind: "videoOnly", height: 1080, vcodec: "avc1", fps: 60, tbr: 2000 }),
]);

describe("qualityOptions", () => {
  it("offers best, then one option per resolution with the best audio", () => {
    const options = qualityOptions(youtubeLike);
    expect(options.map((o) => o.label)).toEqual(["Best available", "1080p", "360p"]);
    const hd = options[1];
    expect(hd?.selection.format).toBe("137+140");
    expect(hd?.detail).toBe("mp4 · H.264 · 49.6 MB");
    expect(hd?.info).toMatchObject({ height: 1080, width: 1920, acodec: "mp4a.40.2" });
    // A muxed format needs no extra audio.
    expect(options[2]?.selection.format).toBe("18");
  });

  it("falls back to listing formats when resolutions are unknown", () => {
    const options = qualityOptions(result([fmt({ id: "mp4", ext: "mp4" })]));
    expect(options.map((o) => o.selection.format)).toEqual(["bv*+ba/b", "mp4"]);
  });

  it("asks yt-dlp for any audio when the page has none listed separately", () => {
    const options = qualityOptions(
      result([fmt({ id: "22", kind: "videoOnly", height: 720, tbr: 1 })]),
    );
    expect(options[1]?.selection.format).toBe("22+ba/22");
  });
});

describe("helpers", () => {
  it("names codecs", () => {
    expect(codecName("avc1.640028")).toBe("H.264");
    expect(codecName("vp09.00.40.08")).toBe("VP9");
    expect(codecName("av01.0.08M")).toBe("AV1");
    expect(codecName("mp4a.40.2")).toBe("AAC");
    expect(codecName(null)).toBeNull();
  });

  it("picks the best audio and builds audio selections", () => {
    expect(bestAudio(youtubeLike.formats)?.id).toBe("140");
    expect(hasAudio(youtubeLike)).toBe(true);
    expect(hasAudio(result([fmt({ kind: "videoOnly", height: 1 })]))).toBe(false);
    expect(audioSelection("mp3", ["en"])).toEqual({
      format: "ba/b",
      audioFormat: "mp3",
      subtitles: ["en"],
    });
  });

  it("separates uploaded subtitles from auto-generated ones", () => {
    const { uploaded, automatic } = splitSubtitles(youtubeLike.subtitles);
    expect(uploaded.map((t) => t.language)).toEqual(["en"]);
    expect(automatic.map((t) => t.language)).toEqual(["fr"]);
  });

  it("builds display metadata", () => {
    expect(mediaInfo(youtubeLike, qualityOptions(youtubeLike)[1])).toMatchObject({
      title: "Talk",
      duration: 120,
      thumbnail: "https://i.example/t.jpg",
      height: 1080,
    });
  });
});

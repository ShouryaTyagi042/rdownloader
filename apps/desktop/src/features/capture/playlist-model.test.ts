import type { DownloadTask, PlaylistItemView } from "@rdownloader/shared";
import { describe, expect, it } from "vitest";

import { fromList } from "@/features/downloads/model";
import { makeTask } from "@/test/backend";

import {
  entryStatus,
  playlistProgress,
  previewName,
  resultSummary,
  sanitize,
  templateError,
} from "./playlist-model";

function item(overrides: Partial<PlaylistItemView> = {}): PlaylistItemView {
  return {
    entryId: "e1",
    position: 1,
    url: "https://v.example/1",
    title: "Episode: One/Two",
    duration: 60,
    thumbnail: null,
    selected: true,
    downloadId: null,
    skipReason: null,
    ...overrides,
  };
}

const ID = (n: number) => `00000000-0000-4000-8000-00000000000${String(n)}`;
const task = (n: number, overrides: Record<string, unknown>): DownloadTask =>
  makeTask({ id: ID(n), ...overrides });

describe("entry status and progress", () => {
  const downloads = fromList([
    task(1, { status: "completed", completedAt: "2026-12-28T00:00:00Z" }),
    task(2, {
      status: "downloading",
      speedBps: 1,
      connections: 1,
      downloadedBytes: 250,
      totalBytes: 1000,
    }),
    task(3, { status: "failed", error: { code: "x", message: "gone" } }),
  ]);
  const items = [
    item({ entryId: "a", downloadId: ID(1) }),
    item({ entryId: "b", downloadId: ID(2) }),
    item({ entryId: "c", downloadId: ID(3) }),
    item({ entryId: "d", skipReason: "duplicate" }),
    item({ entryId: "e" }),
  ];

  it("derives each entry's status from its download", () => {
    expect(items.map((i) => entryStatus(i, downloads).kind)).toEqual([
      "completed",
      "active",
      "failed",
      "skipped",
      "new",
    ]);
    expect(entryStatus(items[1] ?? item(), downloads)).toEqual({
      kind: "active",
      label: "Downloading",
      percent: 25,
    });
  });

  it("counts playlist progress", () => {
    expect(playlistProgress(items, downloads)).toEqual({
      total: 5,
      started: 3,
      completed: 1,
      active: 1,
      failed: 1,
      skipped: 1,
    });
  });
});

describe("templates", () => {
  it("validates like the backend", () => {
    expect(templateError("{index} - {title}")).toBeNull();
    expect(templateError("../{title}")).toMatch(/folders/);
    expect(templateError("{uploader}")).toMatch(/Unknown placeholder/);
    expect(templateError("fixed")).toMatch(/own name/);
    expect(templateError("{title")).toMatch(/Unmatched/);
  });

  it("previews names like the backend renders them", () => {
    expect(previewName("{index} - {title}", item({ position: 7 }), 120, "Talks")).toBe(
      "007 - Episode_ One_Two",
    );
    expect(previewName("{playlist} {index}", item({ position: 3 }), 9, "My: List")).toBe(
      "My_ List 03",
    );
    expect(sanitize("  ..hidden..  ")).toBe("hidden");
  });
});

describe("resultSummary", () => {
  it("describes what happened", () => {
    expect(
      resultSummary({
        queued: [{ entryId: "a", downloadId: ID(1) }],
        skipped: [
          { entryId: "b", reason: "alreadyDownloaded" },
          { entryId: "c", reason: "alreadyDownloaded" },
        ],
        failed: [{ entryId: "d", message: "x" }],
      }),
    ).toBe("Queued 1 · skipped 2 (already downloaded) · 1 failed");
  });
});

import type { DownloadTask } from "@rdownloader/shared";
import { describe, expect, it } from "vitest";

import {
  EMPTY_COLLECTION,
  applyProgress,
  availableActions,
  displayName,
  fromList,
  groupOf,
  upsert,
} from "./model";

function task(overrides: Partial<DownloadTask> = {}): DownloadTask {
  return {
    id: "a",
    url: "https://example.com/files/report%202024.pdf",
    filename: null,
    destinationDir: "/dl",
    filePath: null,
    totalBytes: null,
    downloadedBytes: 0,
    origin: "manual",
    createdAt: "2026-12-28T00:00:00Z",
    startedAt: null,
    status: "queued",
    ...overrides,
  } as DownloadTask;
}

describe("collection updates", () => {
  it("adds new downloads at the top and replaces existing ones in place", () => {
    let c = fromList([task({ id: "a" }), task({ id: "b" })]);
    c = upsert(c, task({ id: "c" }));
    expect(c.order).toEqual(["c", "a", "b"]);

    c = upsert(c, task({ id: "b", status: "cancelled" }));
    expect(c.order).toEqual(["c", "a", "b"]);
    expect(c.byId.b?.status).toBe("cancelled");
  });

  it("applies progress and speed to downloading tasks", () => {
    const c = upsert(
      EMPTY_COLLECTION,
      task({ status: "downloading", speedBps: 0, connections: 0 }),
    );
    const next = applyProgress(c, [
      { id: "a", downloadedBytes: 500, totalBytes: 1000, speedBps: 50, connections: 4 },
    ]);
    const updated = next.byId.a;
    expect(updated?.downloadedBytes).toBe(500);
    expect(updated?.totalBytes).toBe(1000);
    expect(updated?.status === "downloading" && updated.speedBps).toBe(50);
  });

  it("never moves progress backwards and ignores unknown ids", () => {
    const c = upsert(EMPTY_COLLECTION, task({ downloadedBytes: 800 }));
    const next = applyProgress(c, [
      { id: "a", downloadedBytes: 100, totalBytes: null, speedBps: 0, connections: 0 },
      { id: "zzz", downloadedBytes: 1, totalBytes: 1, speedBps: 1, connections: 1 },
    ]);
    expect(next.byId.a?.downloadedBytes).toBe(800);
    expect(next.order).toEqual(["a"]);
  });

  it("returns the same object when there is nothing to apply", () => {
    const c = fromList([task()]);
    expect(applyProgress(c, [])).toBe(c);
  });
});

describe("displayName", () => {
  it("prefers the file name", () => {
    expect(displayName(task({ filename: "x.zip" }))).toBe("x.zip");
  });

  it("falls back to the decoded last URL segment, then the host", () => {
    expect(displayName(task())).toBe("report 2024.pdf");
    expect(displayName(task({ url: "https://example.com/" }))).toBe("example.com");
  });
});

describe("availableActions", () => {
  it.each([
    ["queued", ["pause", "cancel"]],
    ["downloading", ["pause", "cancel"]],
    ["paused", ["resume", "cancel"]],
    ["failed", ["retry"]],
    ["completed", []],
    ["cancelled", []],
  ] as const)("%s → %p", (status, actions) => {
    expect(availableActions(task({ status }))).toEqual(actions);
  });
});

describe("groupOf", () => {
  it("separates finished downloads from active ones", () => {
    expect(groupOf(task({ status: "paused" }))).toBe("active");
    expect(groupOf(task({ status: "failed" }))).toBe("active");
    expect(groupOf(task({ status: "cancelled" }))).toBe("finished");
  });
});

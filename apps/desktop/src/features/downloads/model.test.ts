import type { DownloadTask } from "@rdownloader/shared";
import { describe, expect, it } from "vitest";

import {
  EMPTY_COLLECTION,
  applyProgress,
  availableActions,
  bulkTargets,
  displayName,
  filterCounts,
  folders,
  fromList,
  groupOf,
  linksOf,
  matchesSearch,
  menuActions,
  primaryActions,
  queueSummary,
  rangeBetween,
  remove,
  sections,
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
    priority: 0,
    kind: "file",
    title: null,
    thumbnail: null,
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

describe("actions", () => {
  it.each([
    ["queued", ["pause", "cancel"], ["moveTop", "moveBottom"]],
    ["downloading", ["pause", "cancel"], []],
    ["paused", ["resume", "cancel"], ["moveTop", "moveBottom"]],
    ["failed", ["retry"], ["remove"]],
    ["completed", ["open", "reveal"], ["remove"]],
    ["cancelled", [], ["remove"]],
  ] as const)("%s → buttons %p, menu %p", (status, buttons, menu) => {
    const t = task({ status });
    expect(primaryActions(t)).toEqual(buttons);
    expect(menuActions(t)).toEqual(menu);
    expect(availableActions(t)).toEqual([...buttons, ...menu]);
  });
});

describe("groups, filters and search", () => {
  const all = fromList([
    task({ id: "d", status: "downloading", filename: "movie.mkv" }),
    task({ id: "q1", status: "queued", priority: 0, createdAt: "2026-12-28T01:00:00Z" }),
    task({ id: "q2", status: "paused", priority: 5, createdAt: "2026-12-28T02:00:00Z" }),
    task({ id: "q3", status: "queued", priority: 0, createdAt: "2026-12-28T00:00:00Z" }),
    task({ id: "f", status: "failed" }),
    task({ id: "c", status: "completed", filename: "notes.pdf" }),
    task({ id: "x", status: "cancelled" }),
  ]);

  it("assigns every status to one group", () => {
    expect(groupOf(task({ status: "downloading" }))).toBe("active");
    expect(groupOf(task({ status: "paused" }))).toBe("queued");
    expect(groupOf(task({ status: "failed" }))).toBe("failed");
    expect(groupOf(task({ status: "cancelled" }))).toBe("finished");
  });

  it("orders sections and sorts the queue by priority, then age", () => {
    const result = sections(all, "all", "");
    expect(result.map((s) => s.group)).toEqual(["active", "queued", "failed", "finished"]);
    expect(result[1]?.tasks.map((t) => t.id)).toEqual(["q2", "q3", "q1"]);
  });

  it("filters by tab", () => {
    expect(sections(all, "completed", "").flatMap((s) => s.tasks.map((t) => t.id))).toEqual(["c"]);
    expect(sections(all, "failed", "").flatMap((s) => s.tasks.map((t) => t.id))).toEqual([
      "f",
      "x",
    ]);
  });

  it("counts every tab", () => {
    expect(filterCounts(all)).toEqual({ all: 7, active: 1, queued: 3, completed: 1, failed: 2 });
  });

  it("searches name and URL, case-insensitively", () => {
    expect(matchesSearch(task({ filename: "Movie.MKV" }), "movie")).toBe(true);
    expect(matchesSearch(task(), "example.com/files")).toBe(true);
    expect(matchesSearch(task(), "nothing")).toBe(false);
    expect(matchesSearch(task(), "   ")).toBe(true);
    expect(sections(all, "all", "notes").flatMap((s) => s.tasks.map((t) => t.id))).toEqual(["c"]);
  });

  it("summarises the queue", () => {
    expect(queueSummary(all)).toEqual({ downloading: 1, waiting: 2, paused: 1 });
  });

  it("removes downloads", () => {
    const next = remove(all, "f");
    expect(next.order).not.toContain("f");
    expect(next.byId.f).toBeUndefined();
    expect(remove(next, "missing")).toBe(next);
  });
});

describe("folders", () => {
  it("labels folders relative to the folder they share", () => {
    const list = folders(
      fromList([
        task({ id: "a", destinationDir: "/home/me/Downloads" }),
        task({ id: "b", destinationDir: "/home/me/Downloads/Sample course/" }),
        task({ id: "c", destinationDir: "/home/me/Downloads/Sample course" }),
      ]),
    );
    expect(list).toEqual([
      { path: "/home/me/Downloads", label: "Downloads", count: 1 },
      {
        path: "/home/me/Downloads/Sample course",
        label: "Downloads/Sample course",
        count: 2,
      },
    ]);
  });

  it("filters sections to one folder", () => {
    const c = fromList([
      task({ id: "a", destinationDir: "/dl" }),
      task({ id: "b", destinationDir: "/dl/sub" }),
    ]);
    expect(sections(c, "all", "", "/dl/sub").flatMap((s) => s.tasks.map((t) => t.id))).toEqual([
      "b",
    ]);
    expect(sections(c, "all", "", null).flatMap((s) => s.tasks)).toHaveLength(2);
  });
});

describe("multiple selection", () => {
  const tasks = [
    task({
      id: "a",
      status: "downloading",
      speedBps: 1,
      connections: 1,
      pageUrl: "https://example.com/p/1",
    }),
    task({
      id: "b",
      status: "paused",
      byUser: true,
      note: null,
      pageUrl: "https://example.com/p/1",
    }),
    task({ id: "c", status: "completed", completedAt: "2026-12-28T00:00:00Z" }),
  ];

  it("applies an action only where the state allows it", () => {
    expect(bulkTargets(tasks, "pause").map((t) => t.id)).toEqual(["a"]);
    expect(bulkTargets(tasks, "resume").map((t) => t.id)).toEqual(["b"]);
    expect(bulkTargets(tasks, "openPage").map((t) => t.id)).toEqual(["a", "b"]);
    expect(bulkTargets(tasks, "remove").map((t) => t.id)).toEqual(["c"]);
  });

  it("collects links without duplicates", () => {
    expect(linksOf(tasks, "pageUrl")).toEqual(["https://example.com/p/1"]);
    expect(linksOf(tasks, "url")).toEqual(["https://example.com/files/report%202024.pdf"]);
  });

  it("selects a range in either direction", () => {
    expect(rangeBetween(["a", "b", "c", "d"], "c", "a")).toEqual(["a", "b", "c"]);
    expect(rangeBetween(["a", "b"], "x", "b")).toEqual(["b"]);
  });
});

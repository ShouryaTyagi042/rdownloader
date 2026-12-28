import { describe, expect, it } from "vitest";

import { buildRequest, defaultStartAt, emptyForm } from "@/features/downloads/add-request";

import {
  describeRule,
  describeSchedule,
  emptyRule,
  emptySchedule,
  minutesToTime,
  splitList,
  timeToMinutes,
} from "./automation-model";

describe("automation model", () => {
  it("summarises rules", () => {
    expect(
      describeRule({
        ...emptyRule(),
        name: "x",
        conditions: { domains: ["example.com"], extensions: ["pdf"], categories: ["document"] },
        actions: { folder: "/Docs", skipIfExists: true, speedLimitBps: 102_400, priority: "high" },
      }),
    ).toBe(
      "example.com · PDF files · document → save to /Docs, skip if the file exists, limit to 100 KB/s, start first",
    );
    expect(describeRule({ ...emptyRule(), actions: { skipIfExists: true } })).toBe(
      "Every download → skip if the file exists",
    );
  });

  it("summarises schedules, including overnight ones", () => {
    expect(describeSchedule(emptySchedule())).toBe("Mon–Fri 09:00–18:00 · 500 KB/s");
    expect(
      describeSchedule({
        ...emptySchedule(),
        days: [5, 6],
        startMinute: 23 * 60,
        endMinute: 6 * 60,
      }),
    ).toBe("Sat, Sun 23:00–06:00 (overnight) · 500 KB/s");
    expect(describeSchedule({ ...emptySchedule(), days: [0, 1, 2, 3, 4, 5, 6] })).toMatch(
      /^Every day/,
    );
  });

  it("converts times and lists", () => {
    expect(minutesToTime(9 * 60 + 5)).toBe("09:05");
    expect(timeToMinutes("23:30")).toBe(1410);
    expect(splitList(" a.com, b.org  c.net,,")).toEqual(["a.com", "b.org", "c.net"]);
  });

  it("schedules downloads for later", () => {
    const now = new Date(2026, 11, 28, 20, 14, 30);
    expect(defaultStartAt(now)).toBe("2026-12-28T21:14");
    const req = buildRequest({
      ...emptyForm(),
      url: "https://x.org/a.zip",
      mode: "later",
      startAt: "2026-12-28T21:14",
    });
    expect(req.scheduledAt).toBe(new Date(2026, 11, 28, 21, 14).toISOString());
    expect(req.queuePosition).toBe("back");
  });
});

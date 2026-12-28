/** Labels, presets and form conversions for rules and bandwidth schedules. */
import type { BandwidthSchedule, Category, DownloadRule } from "@rdownloader/shared";

import { CATEGORY_LABEL } from "@/features/library/library-model";
import { formatSpeed } from "@/lib/format";

export const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;

export function emptyRule(): DownloadRule {
  return {
    id: "",
    name: "",
    enabled: true,
    conditions: { domains: [], extensions: [], categories: [] },
    actions: { skipIfExists: false },
  };
}

export interface RulePreset {
  key: string;
  label: string;
  rule: DownloadRule;
}

/** One-click starting points for the brief's example rules. */
export const RULE_PRESETS: readonly RulePreset[] = [
  {
    key: "pdf",
    label: "PDFs → Documents",
    rule: {
      ...emptyRule(),
      name: "PDFs → Documents",
      conditions: { domains: [], extensions: ["pdf"], categories: [] },
    },
  },
  {
    key: "audio",
    label: "Audio → Music",
    rule: {
      ...emptyRule(),
      name: "Audio → Music",
      conditions: { domains: [], extensions: [], categories: ["audio", "podcast"] },
    },
  },
  {
    key: "site",
    label: "A website → its own folder",
    rule: { ...emptyRule(), name: "Website folder" },
  },
  {
    key: "skip",
    label: "Skip files that already exist",
    rule: {
      ...emptyRule(),
      name: "Skip existing files",
      actions: { skipIfExists: true },
    },
  },
];

/** "Sites example.com · PDF files → /Users/me/Documents · skip existing". */
export function describeRule(rule: DownloadRule): string {
  const when: string[] = [];
  const { domains, extensions, categories } = rule.conditions;
  if (domains.length > 0) when.push(domains.join(", "));
  if (extensions.length > 0)
    when.push(`${extensions.map((e) => e.toUpperCase()).join(", ")} files`);
  if (categories.length > 0)
    when.push(categories.map((c) => CATEGORY_LABEL[c].toLowerCase()).join(", "));
  const then: string[] = [];
  const a = rule.actions;
  if (a.folder) then.push(`save to ${a.folder}`);
  if (a.skipIfExists) then.push("skip if the file exists");
  if (a.speedLimitBps !== undefined) then.push(`limit to ${formatSpeed(a.speedLimitBps)}`);
  if (a.priority) then.push(a.priority === "high" ? "start first" : "start last");
  return `${when.length > 0 ? when.join(" · ") : "Every download"} → ${then.join(", ") || "nothing"}`;
}

/** "a.com, b.org" → ["a.com", "b.org"]. */
export function splitList(text: string): string[] {
  return text
    .split(/[,\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

export function toggleCategory(list: readonly Category[], c: Category): Category[] {
  return list.includes(c) ? list.filter((x) => x !== c) : [...list, c];
}

export function minutesToTime(m: number): string {
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

export function timeToMinutes(t: string): number {
  const [h, m] = t.split(":").map((x) => Number.parseInt(x, 10));
  return (h ?? 0) * 60 + (m ?? 0);
}

export function emptySchedule(): BandwidthSchedule {
  return {
    id: "",
    name: "Work hours",
    enabled: true,
    days: [0, 1, 2, 3, 4],
    startMinute: 9 * 60,
    endMinute: 18 * 60,
    limitBps: 500 * 1024,
  };
}

/** "Mon–Fri 09:00–18:00 · 500 KB/s". */
export function describeSchedule(s: BandwidthSchedule): string {
  const sorted = [...s.days].sort((a, b) => a - b);
  const consecutive = sorted.every((d, i) => i === 0 || d === (sorted[i - 1] ?? -2) + 1);
  const first = sorted[0];
  const last = sorted.at(-1);
  const days =
    sorted.length === 7
      ? "Every day"
      : consecutive && sorted.length > 2 && first !== undefined && last !== undefined
        ? `${DAYS[first] ?? ""}–${DAYS[last] ?? ""}`
        : sorted.map((d) => DAYS[d] ?? "").join(", ");
  const overnight = s.endMinute < s.startMinute ? " (overnight)" : "";
  return `${days} ${minutesToTime(s.startMinute)}–${minutesToTime(s.endMinute)}${overnight} · ${formatSpeed(s.limitBps)}`;
}

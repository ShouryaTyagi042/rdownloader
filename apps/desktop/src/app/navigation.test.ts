import { describe, expect, it } from "vitest";

import { VIEWS, nextFocusIndex, viewForShortcut } from "./navigation";

describe("nextFocusIndex", () => {
  it.each([
    ["ArrowDown", 0, 1],
    ["ArrowDown", 4, 0],
    ["ArrowUp", 0, 4],
    ["ArrowUp", 3, 2],
    ["Home", 3, 0],
    ["End", 1, 4],
  ])("%s from %i → %i", (key, from, to) => {
    expect(nextFocusIndex(key, from, 5)).toBe(to);
  });

  it("ignores unrelated keys", () => {
    expect(nextFocusIndex("a", 2, 5)).toBeUndefined();
  });
});

describe("viewForShortcut", () => {
  it("maps each digit to its view", () => {
    for (const view of VIEWS) expect(viewForShortcut(view.shortcut)).toBe(view.id);
  });

  it("returns undefined for unmapped keys", () => {
    expect(viewForShortcut("9")).toBeUndefined();
  });

  it("gives every view a unique shortcut", () => {
    const keys = VIEWS.map((v) => v.shortcut);
    expect(new Set(keys).size).toBe(keys.length);
  });
});

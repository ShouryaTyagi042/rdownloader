import { readdirSync, statSync } from "node:fs";
import { join } from "node:path";

import type { Page } from "@playwright/test";

import { EXTENSION_ID, expect, startApp, startSite, stopApp, test } from "./fixtures";

/** Sends a message to the service worker *as the popup* (from the popup page). */
async function asPopup(
  popup: Page,
  message: unknown,
): Promise<{ ok: boolean; result?: unknown; error?: string }> {
  return popup.evaluate((m) => chrome.runtime.sendMessage(m), message);
}

async function openPopup(page: Page): Promise<void> {
  await page.goto(`chrome-extension://${EXTENSION_ID}/popup.html`);
}

test("the manifest key gives the extension its fixed id", ({ worker }) => {
  expect(worker.url()).toBe(`chrome-extension://${EXTENSION_ID}/background.js`);
});

test("detects page media, downloads through the app, and tracks progress", async ({
  context,
  work,
  bridgeDir,
}) => {
  const site = await startSite(join(work, "site"));
  const app = await startApp(join(work, "data"), bridgeDir);
  try {
    const content = await context.newPage();
    await content.goto(`${site.origin}/page.html`);
    const popup = await context.newPage();
    await openPopup(popup);
    const tabId = await popup.evaluate(async (url) => {
      const [tab] = await chrome.tabs.query({ url });
      return tab?.id;
    }, `${site.origin}/page.html`);
    if (tabId === undefined) throw new Error("content tab not found");

    // Scan the page (the popup does this when it opens on a tab).
    expect((await asPopup(popup, { type: "popup.scan", tabId })).ok).toBe(true);
    await expect
      .poll(() => popup.evaluate((id) => chrome.action.getBadgeText({ tabId: id }), tabId))
      .toBe("2");

    // The popup UI shows the live connection to the app.
    await expect(popup.getByText("Connected to RDownloader")).toBeVisible();

    const sent = await asPopup(popup, {
      type: "popup.download",
      tabId,
      items: [{ url: `${site.origin}/files/clip.mp4`, filename: "clip.mp4" }],
    });
    expect(sent.ok).toBe(true);
    expect((sent.result as { ok: boolean }[])[0]?.ok).toBe(true);

    // The download completes in the app and the popup lists it.
    const file = join(work, "data", "downloads", "clip.mp4");
    await expect
      .poll(
        () => {
          try {
            return statSync(file).size;
          } catch {
            return 0;
          }
        },
        { timeout: 30_000 },
      )
      .toBe(1024 * 1024);
    await expect(
      popup.getByRole("region", { name: "Downloads" }).getByText("clip.mp4"),
    ).toBeVisible();
    await expect(popup.getByText(/^Completed/)).toBeVisible({ timeout: 15_000 });
    expect(readdirSync(join(work, "data", "downloads"))).not.toContain("clip.mp4.aria2");
  } finally {
    await stopApp(app);
    site.server.close();
  }
});

test("sends a page to the app's Media Capture", async ({ context, work, bridgeDir }) => {
  const site = await startSite(join(work, "site"));
  const app = await startApp(join(work, "data"), bridgeDir);
  try {
    const content = await context.newPage();
    await content.goto(`${site.origin}/page.html`);
    const popup = await context.newPage();
    await openPopup(popup);
    const tabId = await popup.evaluate(
      async (url) => (await chrome.tabs.query({ url }))[0]?.id,
      `${site.origin}/page.html`,
    );
    if (tabId === undefined) throw new Error("content tab not found");

    const page = await asPopup(popup, { type: "popup.capture", tabId });
    expect(page.ok).toBe(true);
    const stream = await asPopup(popup, {
      type: "popup.capture",
      tabId,
      url: `${site.origin}/live/master.m3u8`,
    });
    expect(stream.ok).toBe(true);

    await expect
      .poll(() => app.captures)
      .toEqual([`${site.origin}/page.html`, `${site.origin}/live/master.m3u8`]);
  } finally {
    await stopApp(app);
    site.server.close();
  }
});

test("shows the app as offline and reconnects when it starts", async ({
  context,
  work,
  bridgeDir,
}) => {
  const popup = await context.newPage();
  await openPopup(popup);
  await expect(popup.getByText("RDownloader isn't running")).toBeVisible({ timeout: 15_000 });

  const app = await startApp(join(work, "data"), bridgeDir);
  try {
    // The native host retries in the background; no user action needed.
    await expect(popup.getByText("Connected to RDownloader")).toBeVisible({ timeout: 15_000 });
  } finally {
    await stopApp(app);
  }
  await expect(popup.getByText("RDownloader isn't running")).toBeVisible({ timeout: 15_000 });
});

test("web pages can't talk to the extension", async ({ context, work }) => {
  const site = await startSite(join(work, "site"));
  try {
    const page = await context.newPage();
    await page.goto(`${site.origin}/page.html`);
    const reachable = await page.evaluate((id) => {
      const runtime = (globalThis as { chrome?: { runtime?: { sendMessage?: unknown } } }).chrome
        ?.runtime;
      if (typeof runtime?.sendMessage !== "function") return false;
      try {
        (runtime.sendMessage as (id: string, m: unknown) => void)(id, {
          type: "popup.download",
          tabId: 1,
          items: [{ url: "https://e.com/a" }],
        });
        return true;
      } catch {
        return false;
      }
    }, EXTENSION_ID);
    expect(reachable).toBe(false);
  } finally {
    site.server.close();
  }
});

test.describe("without the native host registered", () => {
  test.use({ registerHost: false });

  test("explains how to install it", async ({ context }) => {
    const popup = await context.newPage();
    await openPopup(popup);
    await expect(popup.getByText(/register-native-host\.sh/)).toBeVisible({ timeout: 15_000 });
  });
});

test("finds big videos across all tabs and downloads them into a subfolder", async ({
  context,
  work,
  bridgeDir,
}) => {
  const site = await startSite(join(work, "site"));
  const app = await startApp(join(work, "data"), bridgeDir);
  try {
    await (await context.newPage()).goto(`${site.origin}/page.html`);
    await (await context.newPage()).goto(`${site.origin}/videos.html`);
    const popup = await context.newPage();
    await openPopup(popup);

    // Only videos of 1 MB or more: clip (1 MB) and lecture (2 MB) pass; the
    // PDF and the 100 KB teaser are hidden once their sizes are looked up.
    const saved = await asPopup(popup, {
      type: "popup.settings",
      settings: { videoOnly: true, minVideoMB: 1, quality: 360, subfolder: false },
    });
    expect(saved.ok).toBe(true);

    await popup.getByRole("tab", { name: /All tabs/ }).click();
    await expect(popup.getByRole("button", { name: "Download all (2)" })).toBeVisible({
      timeout: 15_000,
    });
    await expect(popup.getByText("lecture.mp4")).toBeVisible();
    await expect(popup.getByText("teaser.mp4")).toHaveCount(0);
    await expect(popup.getByText("notes.pdf")).toHaveCount(0);
    await expect(popup.getByText("Showing videos of 1 MB or more.")).toBeVisible();

    await popup.getByLabel("Save in a new subfolder").check();
    await popup.getByLabel("Subfolder name").fill("Open tabs");
    await popup.getByRole("button", { name: "Download all (2)" }).click();

    const folder = join(work, "data", "downloads", "Open tabs");
    const size = (name: string) => {
      try {
        return statSync(join(folder, name)).size;
      } catch {
        return 0;
      }
    };
    await expect.poll(() => size("clip.mp4"), { timeout: 30_000 }).toBe(1024 * 1024);
    await expect.poll(() => size("lecture.mp4"), { timeout: 30_000 }).toBe(2 * 1024 * 1024);
  } finally {
    await stopApp(app);
    site.server.close();
  }
});

test("lists a video once and downloads it in the chosen quality", async ({
  context,
  work,
  bridgeDir,
}) => {
  const site = await startSite(join(work, "site"));
  const app = await startApp(join(work, "data"), bridgeDir);
  try {
    await (await context.newPage()).goto(`${site.origin}/qualities.html`);
    const popup = await context.newPage();
    await openPopup(popup);

    // The popup opens on "All tabs" and scans them by itself.
    // Three <source> qualities plus repeated links are one video; the three
    // opaque links labelled 480p/720p/1080p are another.
    await expect(popup.getByRole("button", { name: "Download all (2)" })).toBeVisible({
      timeout: 15_000,
    });
    const player = popup.getByLabel("Quality for Holiday - the movie.mp4");
    await expect(player.locator("option")).toHaveText(["1080p", "720p", "360p"]);
    await expect(player.locator("option:checked")).toHaveText("360p");
    // No 360p here, so the lowest quality is used.
    const links = popup.getByLabel("Quality for x1.mp4");
    await expect(links.locator("option:checked")).toHaveText("480p");
    await links.selectOption("720p");

    await popup.getByRole("button", { name: "Download all (2)" }).click();
    const downloads = join(work, "data", "downloads");
    const finished = () => {
      try {
        return readdirSync(downloads).sort();
      } catch {
        return [];
      }
    };
    await expect.poll(finished, { timeout: 30_000 }).toEqual(["Holiday - the movie.mp4", "x2.mp4"]);
  } finally {
    await stopApp(app);
    site.server.close();
  }
});

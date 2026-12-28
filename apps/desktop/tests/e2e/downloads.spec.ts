import { expect, test, type Page } from "@playwright/test";

const HARNESS = "/tests/e2e/harness/index.html";

async function open(page: Page) {
  await page.goto(HARNESS);
  await expect(page.getByRole("heading", { level: 1, name: "Downloads" })).toBeVisible();
  await expect(page.getByText("Loading downloads…")).toBeHidden();
}

async function addDownload(page: Page, url: string, mode?: RegExp) {
  await page.getByRole("button", { name: "Add download" }).click();
  const dialog = page.getByRole("dialog", { name: "Add download" });
  await dialog.getByLabel("URL").fill(url);
  if (mode) await dialog.getByText(mode).click();
  await dialog.getByRole("button", { name: "Add download" }).click();
  await expect(dialog).toBeHidden();
}

function row(page: Page, name: string) {
  return page.getByRole("listitem").filter({ hasText: name });
}

test("add, download with live progress, and finish", async ({ page }) => {
  await open(page);
  await expect(page.getByText("No downloads yet")).toBeVisible();

  await addDownload(page, "https://example.com/files/video.mp4");
  await expect(page.getByRole("region", { name: "Queued" })).toContainText("video.mp4");

  const id = "00000000-0000-4000-8000-000000000001";
  await page.evaluate((x) => {
    window.__e2e.start(x, 4 * 1024 * 1024);
    window.__e2e.progress(x, 1024 * 1024, 512 * 1024);
  }, id);

  const r = row(page, "video.mp4");
  await expect(r.getByText("25%")).toBeVisible();
  await expect(r).toContainText("1.0 MB of 4.0 MB · 512 KB/s · 6s left");
  await expect(page.getByText("1 of 3 slots in use · 512 KB/s")).toBeVisible();

  await page.evaluate((x) => {
    window.__e2e.complete(x);
  }, id);
  const finished = page.getByRole("region", { name: "Finished" });
  await expect(finished).toContainText("video.mp4");
  await expect(finished.getByRole("button", { name: "Open video.mp4" })).toBeVisible();
  await finished.getByRole("button", { name: "Show in Finder video.mp4" }).click();
  expect(
    await page.evaluate(() => window.__e2e.calls.some((c) => c.cmd === "reveal_download")),
  ).toBe(true);
});

test("backend validation errors keep the dialog open", async ({ page }) => {
  await open(page);
  await page.getByRole("button", { name: "Add download" }).click();
  const dialog = page.getByRole("dialog", { name: "Add download" });
  // The browser's own URL check accepts ftp:, so the backend's rule is what shows.
  await dialog.getByLabel("URL").fill("ftp://example.com/file");
  await dialog.getByRole("button", { name: "Add download" }).click();
  await expect(dialog.getByRole("alert")).toHaveText("only http and https URLs are supported");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});

test("pause, resume, pause all and resume all", async ({ page }) => {
  await open(page);
  await addDownload(page, "https://example.com/a.bin");
  await addDownload(page, "https://example.com/b.bin");

  await row(page, "a.bin").getByRole("button", { name: "Pause a.bin" }).click();
  await expect(row(page, "a.bin")).toContainText("Paused");
  await row(page, "a.bin").getByRole("button", { name: "Resume a.bin" }).click();
  await expect(row(page, "a.bin")).toContainText("Queued");

  await page.getByRole("button", { name: "Pause all" }).click();
  await expect(page.getByText("2 paused")).toBeVisible();
  await page.getByRole("button", { name: "Resume all" }).click();
  await expect(page.getByText("2 queued")).toBeVisible();
});

test("queue order, filters, search and removal", async ({ page }) => {
  await open(page);
  await addDownload(page, "https://example.com/first.iso");
  await addDownload(page, "https://example.com/second.iso");
  await addDownload(page, "https://example.com/urgent.iso", /Start now/);

  const queued = page.getByRole("region", { name: "Queued" }).getByRole("listitem");
  await expect(queued.first()).toContainText("urgent.iso");

  await row(page, "second.iso")
    .getByRole("button", { name: "More actions for second.iso" })
    .click();
  await page.getByRole("menuitem", { name: "Move to top of queue" }).click();
  await expect(queued.first()).toContainText("second.iso");

  await page.evaluate(() => {
    window.__e2e.fail(
      "00000000-0000-4000-8000-000000000001",
      "The file was not found on the server.",
    );
  });
  await page.getByRole("tab", { name: /Failed/ }).click();
  await expect(page.getByText("first.iso")).toBeVisible();
  await expect(page.getByText("urgent.iso")).toBeHidden();

  await page.getByRole("tab", { name: /All/ }).click();
  await page.keyboard.press("Meta+f");
  await page.keyboard.type("urgent");
  await expect(page.getByText("urgent.iso")).toBeVisible();
  await expect(page.getByText("second.iso")).toBeHidden();
  await page.keyboard.press("Escape");

  await row(page, "first.iso").getByRole("button", { name: "More actions for first.iso" }).click();
  await page.getByRole("menuitem", { name: "Remove from list" }).click();
  await expect(page.getByText("first.iso")).toBeHidden();
});

test("keyboard: ⌘N opens the dialog and ⌘5 opens Settings", async ({ page }) => {
  await open(page);
  await page.keyboard.press("Meta+n");
  await expect(page.getByRole("dialog", { name: "Add download" })).toBeVisible();
  await expect(page.getByLabel("URL")).toBeFocused();
  await page.keyboard.press("Escape");

  await page.keyboard.press("Meta+5");
  await expect(page.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
});

test("settings: folder picker, startup behaviour and save", async ({ page }) => {
  await open(page);
  await page.getByRole("button", { name: /^Settings/ }).click();
  const form = page.getByRole("form", { name: "Download engine settings" });
  await expect(form.getByText("Running · aria2 1.37.0 (e2e fake)")).toBeVisible();

  await form.getByRole("button", { name: /Choose/ }).click();
  await expect(form.getByLabel(/Download folder/)).toHaveValue("/Users/e2e/Picked Folder");
  await form.getByRole("checkbox", { name: /Resume unfinished downloads/ }).uncheck();
  await form.getByRole("button", { name: "Save engine settings" }).click();
  await expect(form.getByRole("button", { name: "Saved" })).toBeVisible();

  const saved = await page.evaluate(
    () => window.__e2e.calls.findLast((c) => c.cmd === "update_engine_settings")?.args,
  );
  expect(saved).toMatchObject({
    settings: { defaultDownloadDir: "/Users/e2e/Picked Folder", resumeOnStartup: false },
  });
});

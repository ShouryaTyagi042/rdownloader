import { expect, test } from "@playwright/test";

const HARNESS = "/tests/e2e/harness/index.html";

test("select playlist entries, batch download, then skip them on a rerun", async ({ page }) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Media Capture/ }).click();
  await page.getByLabel("Media page URL").fill("https://video.example/playlist?list=open");
  await page.keyboard.press("Enter");

  const panel = page.getByRole("region", { name: "Playlist Open Movies" });
  await expect(
    panel.getByRole("list", { name: "Playlist entries" }).getByRole("listitem"),
  ).toHaveCount(3);
  await expect(panel.getByText("3 of 3 selected")).toBeVisible();

  await panel.getByRole("checkbox", { name: "Cosmos Laundromat" }).uncheck();
  await panel.getByLabel("Quality").selectOption("max1080");
  await expect(panel.getByText("e.g. “01 - Sintel”")).toBeVisible();
  await panel.getByRole("button", { name: "Download selected (2)" }).click();
  await expect(panel.getByText("Queued 2.")).toBeVisible();

  const sent = await page.evaluate(
    () => window.__e2e.calls.findLast((c) => c.cmd === "download_playlist")?.args,
  );
  expect(sent).toMatchObject({
    request: { entryIds: ["m1", "m2"], profile: "max1080", nameTemplate: "{index} - {title}" },
  });

  // Engine activity shows up per entry and in the playlist-level progress.
  const first = "00000000-0000-4000-8000-000000000001";
  await page.evaluate((id) => {
    window.__e2e.start(id, 1000);
    window.__e2e.complete(id);
  }, first);
  await expect(panel.getByText("Downloaded", { exact: true })).toBeVisible();
  await expect(panel.getByText(/1 of 2 downloaded · 1 in progress/)).toBeVisible();

  // A rerun of the whole playlist skips what's done or running.
  await panel.getByRole("button", { name: "Download all" }).click();
  await expect(
    panel.getByText(/Queued 1 · skipped 2 \(already downloaded, already in progress\)/),
  ).toBeVisible();

  // The new download appears in Downloads, filed under the playlist folder.
  await panel.getByRole("button", { name: "View downloads" }).click();
  await expect(page.getByRole("region", { name: "Queued" })).toContainText("Cosmos Laundromat");
});

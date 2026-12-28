import { expect, test } from "@playwright/test";

const HARNESS = "/tests/e2e/harness/index.html";

test("capture a media page, choose a quality and download it", async ({ page }) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Media Capture/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Media Capture" })).toBeVisible();

  await page.getByLabel("Media page URL").fill("https://video.example/watch?v=sintel");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Sintel" })).toBeVisible();
  await expect(page.getByText("Blender · 14m 48s · Example")).toBeVisible();

  await page.getByRole("radio", { name: /1080p/ }).check();
  await page.getByRole("checkbox", { name: "English" }).check();
  await page.getByRole("button", { name: "Download", exact: true }).click();
  await expect(page.getByText("Added “Sintel” to Downloads.")).toBeVisible();

  const sent = await page.evaluate(
    () => window.__e2e.calls.findLast((c) => c.cmd === "add_download")?.args,
  );
  expect(sent).toMatchObject({
    request: {
      media: { format: "137+140", subtitles: ["en"] },
      mediaInfo: { title: "Sintel", height: 1080 },
    },
  });

  await page.getByRole("button", { name: "View" }).click();
  await expect(page.getByRole("region", { name: "Queued" })).toContainText("Sintel");
});

test("unsupported links explain what to do", async ({ page }) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Media Capture/ }).click();
  await page.getByLabel("Media page URL").fill("https://news.example/article");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toContainText("isn't supported");
});

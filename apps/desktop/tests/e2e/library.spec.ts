import { expect, test } from "@playwright/test";

const HARNESS = "/tests/e2e/harness/index.html";

test("library: browse by type, search, spot duplicates and recategorise", async ({ page }) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Library/ }).click();
  const grid = page.getByRole("region", { name: "Library items" });
  await expect(grid.getByRole("listitem")).toHaveCount(5);
  await expect(
    page.getByRole("region", { name: "Recently downloaded" }).getByRole("listitem"),
  ).toHaveCount(5);
  await expect(grid.getByRole("listitem", { name: "Sintel" })).toContainText(
    "14m 48s · 1080p · MP4",
  );

  const filters = page.getByRole("toolbar", { name: "Filter by type" });
  await filters.getByRole("button", { name: /Podcasts 1/ }).click();
  await expect(grid.getByRole("listitem")).toHaveCount(1);
  await expect(grid).toContainText("Open Source Podcast Episode 12");

  await filters.getByRole("button", { name: /Duplicates 2/ }).click();
  await expect(grid.getByRole("listitem")).toHaveCount(2);
  await expect(grid.getByText("1 duplicate")).toHaveCount(2);

  await filters.getByRole("button", { name: /All 5/ }).click();
  await page.getByLabel("Search library").fill("tears ste");
  await expect(grid.getByRole("listitem")).toHaveCount(2);
  await expect(filters.getByRole("button", { name: /Videos 2/ })).toBeVisible();
  await page.getByLabel("Search library").fill("");
  await expect(grid.getByRole("listitem")).toHaveCount(5);

  const pdf = grid.getByRole("listitem", { name: "Rust manual" });
  await pdf.getByRole("button", { name: "More actions for Rust manual" }).click();
  await page.getByRole("menuitem", { name: "Mark as course" }).click();
  await expect(pdf).toContainText("Course (set by you)");
  await expect(filters.getByRole("button", { name: /Courses 1/ })).toBeVisible();
});

test("library settings: organise new downloads into category folders", async ({ page }) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Settings/ }).click();
  const form = page.getByRole("form", { name: "Library organisation" });
  await form.getByLabel("Move new downloads into a folder for their category").check();
  await form.getByRole("button", { name: "Choose audio folder" }).click();
  await expect(form.getByText("/Users/e2e/Picked Folder")).toBeVisible();
  await form.getByRole("button", { name: "Save library settings" }).click();
  await expect(form.getByText("Saved", { exact: true })).toBeVisible();
  const sent = await page.evaluate(
    () => window.__e2e.calls.findLast((c) => c.cmd === "update_library_settings")?.args,
  );
  expect(sent).toEqual({
    settings: { organizeByCategory: true, folders: { audio: "/Users/e2e/Picked Folder" } },
  });
});

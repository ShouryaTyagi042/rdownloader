import { expect, test } from "@playwright/test";

const HARNESS = "/tests/e2e/harness/index.html";

test("rules: a PDF rule files downloads into its folder and can be switched off", async ({
  page,
}) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Settings/ }).click();
  await page.getByRole("button", { name: "PDFs → Documents" }).click();
  const editor = page.getByRole("form", { name: "Edit rule" });
  await editor.getByRole("button", { name: /Choose/ }).click();
  await expect(editor.getByText("/Users/e2e/Picked Folder")).toBeVisible();
  await editor.getByRole("button", { name: "Save rule" }).click();
  const list = page.getByRole("list", { name: "Download rules" });
  await expect(list).toContainText("PDF files → save to /Users/e2e/Picked Folder");

  await page.getByRole("button", { name: /^Downloads/ }).click();
  await page
    .getByRole("button", { name: /Add download/ })
    .first()
    .click();
  const add = page.getByRole("form", { name: "Add download" });
  await add.getByLabel("URL").fill("https://files.example/report.pdf");
  await add.getByRole("button", { name: "Add download" }).click();
  await expect(page.getByText("Rule: PDFs → Documents")).toBeVisible();

  // Adding the same link again asks first.
  await page
    .getByRole("button", { name: /Add download/ })
    .first()
    .click();
  await add.getByLabel("URL").fill("https://files.example/report.pdf");
  await add.getByRole("button", { name: "Add download" }).click();
  await expect(add.getByText("This link is already in your downloads.")).toBeVisible();
  await add.getByRole("button", { name: "Download anyway" }).click();
  await expect(add).toBeHidden();
  const sent = await page.evaluate(
    () => window.__e2e.calls.filter((c) => c.cmd === "add_download").at(-1)?.args,
  );
  expect(sent).toMatchObject({
    request: { url: "https://files.example/report.pdf", allowDuplicate: true },
  });

  // Switch the rule off.
  await page.getByRole("button", { name: /^Settings/ }).click();
  await page.getByRole("switch", { name: "Enable PDFs → Documents" }).uncheck();
  await expect(page.getByRole("switch", { name: "Enable PDFs → Documents" })).not.toBeChecked();
});

test("bandwidth schedule and automation settings", async ({ page }) => {
  await page.goto(HARNESS);
  await page.getByRole("button", { name: /^Settings/ }).click();
  await page.getByRole("button", { name: "New schedule" }).click();
  const editor = page.getByRole("form", { name: "Edit schedule" });
  await editor.getByLabel("From").fill("22:00");
  await editor.getByLabel("To").fill("07:00");
  await editor.getByRole("button", { name: "Save schedule" }).click();
  await expect(page.getByRole("list", { name: "Bandwidth schedules" })).toContainText(
    "Mon–Fri 22:00–07:00 (overnight) · 500 KB/s",
  );

  const form = page.getByRole("form", { name: "Automation" });
  await form.getByLabel("Low disk threshold (MB)").fill("2048");
  await form.getByRole("button", { name: "Save automation settings" }).click();
  await expect(form.getByText("Saved", { exact: true })).toBeVisible();
});

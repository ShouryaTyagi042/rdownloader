import { defineConfig } from "@playwright/test";

/**
 * The real extension (dist/) in Chromium, talking to the real native host
 * binary and a headless RDownloader backend with real aria2. See
 * tests/e2e/fixtures.ts.
 */
export default defineConfig({
  testDir: "./tests/e2e",
  globalSetup: "./tests/e2e/global-setup.ts",
  fullyParallel: false,
  workers: 1,
  timeout: 60_000,
  reporter: [["list"]],
  use: { trace: "retain-on-failure" },
});

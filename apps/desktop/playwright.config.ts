import { defineConfig, devices } from "@playwright/test";

const PORT = 1430;

/**
 * UI end-to-end tests in WebKit, the engine behind Tauri's macOS window.
 * tauri-driver doesn't support macOS, so the real frontend runs against a
 * test-only fake backend (tests/e2e/harness). Engine behaviour itself is
 * covered by the Rust integration tests against real aria2.
 */
export default defineConfig({
  testDir: "./tests/e2e",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  reporter: [["list"]],
  use: {
    baseURL: `http://localhost:${String(PORT)}`,
    trace: "retain-on-failure",
  },
  projects: [
    {
      name: "webkit",
      use: { ...devices["Desktop Safari"], viewport: { width: 1200, height: 780 } },
    },
  ],
  webServer: {
    command: `pnpm exec vite --port ${String(PORT)} --strictPort`,
    url: `http://localhost:${String(PORT)}/tests/e2e/harness/index.html`,
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});

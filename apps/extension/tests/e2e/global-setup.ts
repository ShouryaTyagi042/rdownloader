import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** Builds the native host and the headless backend used by the tests. */
export default function globalSetup(): void {
  const root = fileURLToPath(new URL("../../../../", import.meta.url));
  execFileSync(
    "cargo",
    [
      "build",
      "-p",
      "rdownloader-host",
      "-p",
      "rdownloader-bridge",
      "--example",
      "headless",
      "--bin",
      "rdownloader-host",
    ],
    {
      cwd: root,
      stdio: "inherit",
      env: { ...process.env, CARGO_BUILD_JOBS: "4" },
    },
  );
  if (!existsSync(fileURLToPath(new URL("../../dist/manifest.json", import.meta.url)))) {
    throw new Error("Build the extension first: pnpm --filter @rdownloader/extension build");
  }
}

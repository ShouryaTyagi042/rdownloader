import { spawn, type ChildProcess } from "node:child_process";
import {
  cpSync,
  createReadStream,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { chromium, test as base, type BrowserContext, type Worker } from "@playwright/test";

export const EXTENSION_ID = "aefohmbgmknbpeoekckkolagmokgddcc";
const HOST_NAME = "io.github.shouryatyagi042.rdownloader.host";
const ROOT = fileURLToPath(new URL("../../../../", import.meta.url));
const DIST = fileURLToPath(new URL("../../dist", import.meta.url));
const HOST_BIN = join(ROOT, "target/debug/rdownloader-host");
const HEADLESS_BIN = join(ROOT, "target/debug/examples/headless");

/** Local site with media links and real files to download. */
export async function startSite(dir: string): Promise<{ server: Server; origin: string }> {
  mkdirSync(join(dir, "files"), { recursive: true });
  writeFileSync(join(dir, "files", "clip.mp4"), Buffer.alloc(1024 * 1024, 7));
  writeFileSync(join(dir, "files", "notes.pdf"), Buffer.alloc(200 * 1024, 1));
  writeFileSync(join(dir, "files", "lecture.mp4"), Buffer.alloc(2 * 1024 * 1024, 3));
  writeFileSync(join(dir, "files", "teaser.mp4"), Buffer.alloc(100 * 1024, 5));
  // Sizes differ, as they do between real qualities.
  for (const [i, name] of ["aaa", "bbb", "ccc", "x1", "x2", "x3"].entries()) {
    writeFileSync(join(dir, "files", `${name}.mp4`), Buffer.alloc((200 + i) * 1024, i));
  }
  const server = createServer((req, res) => {
    const path = new URL(req.url ?? "/", "http://x").pathname;
    if (path === "/page.html") {
      res.setHeader("content-type", "text/html");
      res.end(`<!doctype html><title>Media page</title>
        <a href="/files/clip.mp4">clip</a>
        <a href="/files/notes.pdf">notes</a>
        <a href="/live/master.m3u8">live</a>
        <a href="/about.html">about</a>`);
      return;
    }
    if (path === "/videos.html") {
      res.setHeader("content-type", "text/html");
      res.end(`<!doctype html><title>Video page</title>
        <a href="/files/lecture.mp4">lecture</a>
        <a href="/files/teaser.mp4">teaser</a>`);
      return;
    }
    if (path === "/qualities.html") {
      res.setHeader("content-type", "text/html");
      res.end(`<!doctype html><title>Holiday: the &quot;movie&quot; – Some Site</title><h1>Holiday: the &quot;movie&quot;</h1>
        <video preload="none">
          <source src="/files/ccc.mp4" size="1080">
          <source src="/files/bbb.mp4" size="720">
          <source src="/files/aaa.mp4?token=1" size="360">
        </video>
        <a href="/files/aaa.mp4?token=2">Watch</a>
        <a href="/files/aaa.mp4?utm_source=x#t=10">Watch again</a>
        <ul>
          <li><a href="/files/x1.mp4">480p (10 MB)</a></li>
          <li><a href="/files/x2.mp4">720p (20 MB)</a></li>
          <li><a href="/files/x3.mp4">1080p (30 MB)</a></li>
        </ul>`);
      return;
    }
    if (path.startsWith("/files/")) {
      const file = join(dir, path);
      try {
        res.setHeader("content-length", String(statSync(file).size));
        res.setHeader("content-type", path.endsWith(".pdf") ? "application/pdf" : "video/mp4");
        createReadStream(file).pipe(res);
      } catch {
        res.statusCode = 404;
        res.end();
      }
      return;
    }
    res.statusCode = 404;
    res.end();
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  return { server, origin: `http://127.0.0.1:${String((server.address() as AddressInfo).port)}` };
}

/** The headless RDownloader backend (database, aria2, bridge). */
export type App = ReturnType<typeof spawnHeadless> & { captures: string[] };

function spawnHeadless(dataDir: string, bridgeDir: string) {
  return spawn(HEADLESS_BIN, [], {
    env: { ...process.env, RDOWNLOADER_DATA_DIR: dataDir, RDOWNLOADER_BRIDGE_DIR: bridgeDir },
    stdio: ["ignore", "pipe", "inherit"],
  });
}

export async function startApp(dataDir: string, bridgeDir: string): Promise<App> {
  const child: App = Object.assign(spawnHeadless(dataDir, bridgeDir), { captures: [] as string[] });
  child.stdout.on("data", (chunk: Buffer) => {
    for (const line of chunk.toString().split("\n")) {
      const url = /^RDOWNLOADER_CAPTURE (.+)$/.exec(line)?.[1];
      if (url) child.captures.push(url);
    }
  });
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      reject(new Error("headless app didn't start"));
    }, 20_000);
    child.stdout.on("data", (chunk: Buffer) => {
      if (chunk.toString().includes("RDOWNLOADER_HEADLESS_READY")) {
        clearTimeout(timer);
        resolve();
      }
    });
    child.on("exit", (code) => {
      reject(new Error(`headless app exited with ${String(code)}`));
    });
  });
  return child;
}

export async function stopApp(child: ChildProcess): Promise<void> {
  if (child.exitCode !== null) return;
  const exited = new Promise((resolve) => child.once("exit", resolve));
  child.kill("SIGTERM");
  await exited;
}

interface Fixtures {
  work: string;
  bridgeDir: string;
  context: BrowserContext;
  worker: Worker;
  registerHost: boolean;
}

export const test = base.extend<Fixtures>({
  registerHost: [true, { option: true }],
  // eslint-disable-next-line no-empty-pattern
  work: async ({}, use) => {
    const dir = mkdtempSync(join(tmpdir(), "rd-ext-"));
    await use(dir);
    rmSync(dir, { recursive: true, force: true });
  },
  // eslint-disable-next-line no-empty-pattern
  bridgeDir: async ({}, use) => {
    // Short path: Unix socket paths are limited to ~104 bytes on macOS.
    const dir = mkdtempSync("/tmp/rdpw-");
    await use(join(dir, "b"));
    rmSync(dir, { recursive: true, force: true });
  },
  context: async ({ work, bridgeDir, registerHost }, use) => {
    const profile = join(work, "profile");
    if (registerHost) {
      // Chromium also reads native host manifests from the profile folder.
      mkdirSync(join(profile, "NativeMessagingHosts"), { recursive: true });
      writeFileSync(
        join(profile, "NativeMessagingHosts", `${HOST_NAME}.json`),
        JSON.stringify({
          name: HOST_NAME,
          description: "test",
          path: HOST_BIN,
          type: "stdio",
          allowed_origins: [`chrome-extension://${EXTENSION_ID}/`],
        }),
      );
    }
    // Test copy of the built extension with host access pre-granted. In real
    // use the user grants this by clicking the toolbar icon (activeTab) or
    // "Turn on" in the popup; Playwright can't click browser chrome. The
    // `key`, and so the extension id, is unchanged.
    const extension = join(work, "extension");
    cpSync(DIST, extension, { recursive: true });
    const manifestPath = join(extension, "manifest.json");
    const manifest = JSON.parse(readFileSync(manifestPath, "utf8")) as Record<string, unknown>;
    writeFileSync(manifestPath, JSON.stringify({ ...manifest, host_permissions: ["<all_urls>"] }));
    const context = await chromium.launchPersistentContext(profile, {
      channel: "chromium",
      args: [`--disable-extensions-except=${extension}`, `--load-extension=${extension}`],
      env: { ...process.env, RDOWNLOADER_BRIDGE_DIR: bridgeDir },
    });
    await use(context);
    await context.close();
  },
  worker: async ({ context }, use) => {
    const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent("serviceworker"));
    await use(worker);
  },
});

export { expect } from "@playwright/test";

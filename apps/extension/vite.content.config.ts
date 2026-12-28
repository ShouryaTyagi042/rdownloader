import { fileURLToPath } from "node:url";

import { defineConfig } from "vite";

// The content script is injected with chrome.scripting.executeScript, which
// needs a self-contained classic script.
export default defineConfig({
  build: {
    target: "chrome120",
    outDir: "dist",
    emptyOutDir: false,
    lib: {
      entry: fileURLToPath(new URL("./src/content/index.ts", import.meta.url)),
      formats: ["iife"],
      name: "rdownloaderContent",
      fileName: () => "content.js",
    },
  },
});

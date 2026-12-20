import { resolve } from "node:path";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vitest/config";

// Two windows, two pages: the battery popup and the settings.
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "es2022",
    outDir: "dist",
    rollupOptions: {
      input: {
        popup: resolve(import.meta.dirname, "popup.html"),
        settings: resolve(import.meta.dirname, "settings.html"),
      },
    },
  },
  test: { environment: "happy-dom" },
});

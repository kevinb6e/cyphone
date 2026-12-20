import { defineConfig } from "vite";

// Tauri expects a fixed dev port and no auto-opening of the browser.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "es2021",
  },
});

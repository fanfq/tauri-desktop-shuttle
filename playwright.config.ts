import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests",
  use: {
    screenshot: "on",
    baseURL: "http://127.0.0.1:1422",
    channel: process.env.SHUTTLE_BROWSER || "chrome",
    viewport: { width: 1080, height: 700 },
  },
  webServer: {
    command: "npm run dev -- --host 127.0.0.1 --port 1422",
    url: "http://127.0.0.1:1422",
    reuseExistingServer: false,
  },
});

import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: "tests",
  timeout: 12000,
  workers: 2,
  use: {
    baseURL: "http://127.0.0.1:6106",
    channel: process.env.PW_CHANNEL,
    viewport: { width: 1280, height: 824 },
    reducedMotion: "reduce",
  },
  webServer: {
    command:
      "vite preview --outDir storybook-static --host 127.0.0.1 --port 6106 --strictPort",
    port: 6106,
  },
});

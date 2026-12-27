import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: ".",
  testMatch: "shell.spec.ts",
  timeout: 12000,
  use: {
    baseURL: "http://127.0.0.1:6107",
    channel: process.env.PW_CHANNEL,
    viewport: { width: 1240, height: 752 },
  },
  webServer: {
    command:
      "vite preview --config desktop/vite.config.ts --host 127.0.0.1 --port 6107 --strictPort",
    cwd: process.cwd(),
    port: 6107,
  },
});

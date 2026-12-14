import { defineConfig } from "@playwright/test";

const remote = process.env.VERITY_E2E_URL;
const baseURL = remote || "http://127.0.0.1:4329";
export default defineConfig({
  testDir: "./tests/browser",
  workers: 1,
  timeout: 180_000,
  expect: { timeout: 8_000 },
  use: {
    baseURL,
    viewport: { width: 1366, height: 800 },
    reducedMotion: "reduce",
    launchOptions: { executablePath: process.env.VERITY_TEST_BROWSER },
    screenshot: "only-on-failure",
  },
  webServer: remote
    ? undefined
    : {
        command: "./target/debug/verity",
        url: baseURL + "/api/status",
        env: { VERITY_PORT: "4329", VERITY_CPU: "1", VERITY_MODEL: "off" },
        gracefulShutdown: { signal: "SIGTERM", timeout: 10_000 },
      },
});

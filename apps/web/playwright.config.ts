import { defineConfig } from "@playwright/test";

const baseURL = "http://127.0.0.1:8787";
export default defineConfig({
  testDir: "./tests/e2e",
  use: { baseURL },
  webServer: {
    command: "bun run wrangler dev --local --ip 127.0.0.1 --port 8787",
    url: baseURL,
    env: { WRANGLER_SEND_METRICS: "false" },
  },
});

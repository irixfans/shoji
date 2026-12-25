import { defineConfig, devices } from "@playwright/test";

const port = 4323;

export default defineConfig({
  testDir: "tests",
  use: { baseURL: `http://127.0.0.1:${port}` },
  webServer: { command: `node tools/serve.mjs ${port}`, url: `http://127.0.0.1:${port}/`, reuseExistingServer: false },
  projects: [
    { name: "chromium", use: devices["Desktop Chrome"] },
    { name: "firefox", use: devices["Desktop Firefox"] },
    { name: "webkit", use: devices["Desktop Safari"] },
    { name: "phone", use: devices["Pixel 7"] },
    { name: "narrow-phone", use: { ...devices["Pixel 7"], viewport: { width: 320, height: 640 } } },
  ],
});

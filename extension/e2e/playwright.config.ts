import { defineConfig } from "@playwright/test";

// The extension runs in the system Chromium (Playwright's own browsers are
// not downloaded). `npm run test:e2e` builds the extension first.
export default defineConfig({
  testDir: ".",
  timeout: 30_000,
  workers: 1,
  reporter: [["list"]],
});

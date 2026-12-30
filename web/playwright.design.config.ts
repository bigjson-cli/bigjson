import { defineConfig, devices } from '@playwright/test';

// `npm run design`: every designed screen in `design/screens` is still what the page shows.
// `npm run design -- -u` takes the screens from the page again.

const chromium = process.env.BIGJSON_CHROMIUM;
const PORT = 5198;

export default defineConfig({
  testDir: 'design',
  outputDir: '../target/design-results',
  snapshotPathTemplate: '../design/screens/{arg}{ext}',
  // The demo server counts the matches of every open file, in the time of the page.
  fullyParallel: true,
  workers: 3,
  // A screen with the count of a million records takes half a minute, and longer on a slow machine.
  timeout: 180_000,
  updateSnapshots: 'none',
  reporter: 'list',
  use: {
    ...devices['Desktop Chrome'],
    ...(chromium && { launchOptions: { executablePath: chromium } }),
    baseURL: `http://localhost:${PORT}`,
    colorScheme: 'dark',
    locale: 'en-US',
    timezoneId: 'UTC',
    actionTimeout: 10_000,
    trace: 'off',
  },
  webServer: {
    command: `npx --no-install vite --port ${PORT} --strictPort`,
    port: PORT,
    reuseExistingServer: false,
  },
});

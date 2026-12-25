import { randomUUID } from 'node:crypto';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig, devices } from '@playwright/test';
import { LEFTOVER } from './e2e/leftovers.ts';
import { LARGE_FOLDER } from './e2e/program.ts';

// `npm run e2e`: the built program and the built page in a browser. See
// `e2e/program.ts` for what has to be built first. One browser is chosen with
// `--project`.

/** A Chromium that is on the machine already, of another revision than Playwright's own. */
const chromium = process.env.BIGJSON_CHROMIUM;

// Each worker reads this file, too, and has the variable of the first process. Only a test
// that needs the folder makes it.
process.env[LARGE_FOLDER] ??= join(tmpdir(), `${LEFTOVER}${randomUUID()}`);

export default defineConfig({
  globalSetup: './e2e/setup.ts',
  testDir: 'e2e',
  outputDir: '../target/e2e-results',
  // Each test has a program of its own, and some a large file.
  timeout: 90_000,
  expect: { timeout: 20_000 },
  forbidOnly: Boolean(process.env.CI),
  workers: 2,
  // In CI each step is printed, so that a test that hangs shows where.
  reporter: [['list', { printSteps: Boolean(process.env.CI) }]],
  // An action that hangs says which one it is, long before the test's time is up.
  use: {
    actionTimeout: 20_000,
    trace: 'off',
    screenshot: 'only-on-failure',
    viewport: { width: 1280, height: 720 },
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'], ...(chromium && { launchOptions: { executablePath: chromium } }) },
    },
    { name: 'firefox', use: devices['Desktop Firefox'] },
    { name: 'webkit', use: devices['Desktop Safari'] },
  ],
});

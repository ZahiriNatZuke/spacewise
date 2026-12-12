import { defineConfig } from '@playwright/test';

import base from './playwright.config';

// tsconfig.node.json loads no Node types; this is the only Node global the config reads.
declare const process: { env: Record<string, string | undefined> };

// Regenerates the README screenshots (`pnpm screenshot`). The CI e2e job uses the default config,
// whose test match does not include `*.shot.ts`, so these never run there.
// SCREENSHOT_CHROMIUM may point at a Chromium binary when Playwright's own build is not installed.
const executablePath = process.env.SCREENSHOT_CHROMIUM;

export default defineConfig({
  ...base,
  testMatch: '**/*.shot.ts',
  use: {
    ...base.use,
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 1,
    timezoneId: 'UTC',
    ...(executablePath ? { launchOptions: { executablePath } } : {}),
  },
});

import { defineConfig } from '@playwright/test';

// tsconfig.node.json loads no Node types; this is the only Node global the config reads.
declare const process: { env: Record<string, string | undefined> };

// Same override as playwright.screenshot.config.ts: a Chromium binary for machines where
// Playwright's own build is not installed. CI does not set it.
const executablePath = process.env.SCREENSHOT_CHROMIUM;

export default defineConfig({
  testDir: 'e2e',
  workers: 1,
  fullyParallel: false,
  timeout: 180_000,
  expect: { timeout: 15_000 },
  reporter: [['list']],
  use: {
    baseURL: 'http://localhost:1420',
    browserName: 'chromium',
    headless: true,
    ...(executablePath ? { launchOptions: { executablePath } } : {}),
  },
  webServer: {
    command: 'pnpm exec vite --port 1420 --strictPort',
    // Esperar a main.tsx calienta el optimizador de Vite: sin esto la primera carga tarda más de 40 s.
    url: 'http://localhost:1420/src/main.tsx',
    reuseExistingServer: false,
    timeout: 60_000,
  },
});

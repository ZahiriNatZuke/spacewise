import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  workers: 1,
  fullyParallel: false,
  timeout: 180_000,
  expect: { timeout: 15_000 },
  reporter: [['list']],
  use: { baseURL: 'http://localhost:1420', browserName: 'chromium', headless: true },
  webServer: {
    command: 'pnpm exec vite --port 1420 --strictPort',
    // Esperar a main.tsx calienta el optimizador de Vite: sin esto la primera carga tarda más de 40 s.
    url: 'http://localhost:1420/src/main.tsx',
    reuseExistingServer: false,
    timeout: 60_000,
  },
});

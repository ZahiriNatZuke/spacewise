import { test } from '@playwright/test';

import { goTo, openApp, scanDriveC } from './helpers';

// Not a test: `pnpm screenshot` also renders every screen of the current app, light and dark, with
// the simulator's fictional data, into design/screens/current/. The pictures next to that folder
// are the mockups approved for 0.1 and stay as they are.
const SCREENS = [
  [1, 'resumen'],
  [2, 'explorar'],
  [3, 'limpieza'],
  [4, 'duplicados'],
  [5, 'historial'],
  [6, 'ajustes'],
  [7, 'acerca'],
] as const;

for (const [scheme, name] of [
  ['light', 'claro'],
  ['dark', 'oscuro'],
] as const) {
  test(`design screens (${name})`, async ({ page }) => {
    await page.clock.setFixedTime(new Date('2026-12-01T10:00:00Z'));
    await openApp(page, { lang: 'es', scheme });
    await scanDriveC(page, 'es');
    await page.evaluate(() => document.fonts.ready);
    for (const [view, screen] of SCREENS) {
      await goTo(page, view);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(500);
      await page.screenshot({ path: `design/screens/current/${screen}-${name}.png` });
    }
    await page.goto('/?firstrun=1');
    await page.locator('.welcome').waitFor();
    await page.waitForTimeout(900);
    await page.screenshot({ path: `design/screens/current/bienvenida-${name}.png` });
  });
}

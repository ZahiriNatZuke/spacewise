import { test } from '@playwright/test';

import { goTo, openApp, scanDriveC, type Lang } from './helpers';

// Not a test: `pnpm screenshot` renders Summary, Explore, Cleanup and History with the simulator's
// fictional data and saves them as the README pictures (docs/screenshot*.png).
for (const lang of ['en', 'es'] as const satisfies readonly Lang[]) {
  test(`README screenshot (${lang})`, async ({ page }) => {
    // A fixed clock keeps "Scanned today at …" the same on every run.
    await page.clock.setFixedTime(new Date('2026-12-01T10:00:00Z'));
    await openApp(page, { lang, scheme: 'dark' });
    await scanDriveC(page, lang);
    await page.mouse.move(0, 0);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: `docs/screenshot.${lang}.png` });
    for (const [view, name] of [
      [2, 'explore'],
      [3, 'cleanup'],
      [4, 'history'],
    ] as const) {
      await goTo(page, view);
      if (name === 'history') await page.locator('.runs-columns button').last().click();
      await page.mouse.move(0, 0);
      await page.waitForTimeout(400);
      await page.screenshot({ path: `docs/screenshot-${name}.${lang}.png` });
    }
  });
}

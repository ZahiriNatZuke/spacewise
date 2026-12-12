import { expect, test } from '@playwright/test';

import { openApp, scanDriveC, type Lang } from './helpers';

// Not a test: `pnpm screenshot` renders the Summary of a finished scan with the simulator's
// fictional data and saves it as the README picture (docs/screenshot.en.png, docs/screenshot.es.png).
for (const lang of ['en', 'es'] as const satisfies readonly Lang[]) {
  test(`README screenshot (${lang})`, async ({ page }) => {
    // A fixed clock keeps "Scanned today at …" the same on every run.
    await page.clock.setFixedTime(new Date('2026-12-01T10:00:00Z'));
    await openApp(page, { lang, scheme: 'dark' });
    await scanDriveC(page, lang);
    await expect(page.locator('.cand-exp').first()).toBeVisible();
    await page.mouse.move(0, 0);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: `docs/screenshot.${lang}.png` });
  });
}

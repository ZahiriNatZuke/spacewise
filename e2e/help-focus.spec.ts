import { expect, test, type Page } from '@playwright/test';

import { goTo, openApp, scanDriveC } from './helpers';
import { frames, size, SIZES } from './sizes';

// REQ-050 (audit-0-8-1): with the help panel open, the focused element is never hidden by it.

const FOCUSABLE =
  ':is(a[href], button, input, select, textarea, summary, [tabindex="0"]):not(:disabled):not([tabindex="-1"]):not(.help-panel *)';

const panel = (page: Page) => page.locator('.help-panel');

async function openHelp(page: Page) {
  if ((await panel(page).count()) === 0) await page.keyboard.press('F1');
  await expect(panel(page)).toBeVisible();
}

/**
 * Whether the help panel is what shows at the centre of the focused element, once the app has
 * answered the focus. `null` when it is not, or when the focus is inside the panel.
 */
async function hiddenFocus(page: Page): Promise<string | null> {
  await frames(page);
  return page.evaluate(() => {
    const focused = document.activeElement!;
    if (focused.closest('.help-panel') !== null) return null;
    const box = focused.getBoundingClientRect();
    const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    if (hit === null || hit.closest('.help-panel') === null) return null;
    return `${focused.outerHTML.slice(0, 100)} is under the help panel`;
  });
}

const VIEWS = [
  { name: 'Limpieza', index: 3 },
  { name: 'Ajustes', index: 6 },
] as const;

// A very narrow window and the default one: the panel is as wide in both, and covers much more of one.
for (const dims of [SIZES[0], SIZES[3]]) {
  for (const view of VIEWS) {
    test(`${view.name} ${dims.join('x')}: the help never hides the focus`, async ({ page }) => {
      await page.setViewportSize(size(dims));
      await openApp(page, { lang: 'es' });
      await scanDriveC(page, 'es');
      await goTo(page, view.index);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();

      const controls = page.locator(FOCUSABLE).filter({ visible: true });
      const wrong: string[] = [];
      let keptOpen = 0;
      let closed = 0;
      const check = async () => {
        const hidden = await hiddenFocus(page);
        if (hidden !== null) wrong.push(hidden);
        if ((await panel(page).count()) === 0) closed += 1;
        else keptOpen += 1;
      };

      const total = await controls.count();
      for (let i = 0; i < total; i += 1) {
        await openHelp(page);
        await controls.nth(i).focus();
        await check();
      }

      // By keyboard, backwards out of the panel and into the screen, as far as the panel lasts.
      // Opened afresh, so the focus starts inside it.
      if ((await panel(page).count()) > 0) await page.keyboard.press('Escape');
      await openHelp(page);
      for (let i = 0; i < total && (await panel(page).count()) > 0; i += 1) {
        await page.keyboard.press('Shift+Tab');
        await check();
      }

      expect(wrong).toEqual([]);
      // Both answers were exercised: controls in sight and controls the panel would have covered.
      expect(keptOpen).toBeGreaterThan(0);
      expect(closed).toBeGreaterThan(0);
    });
  }
}

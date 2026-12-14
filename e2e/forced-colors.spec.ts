import { expect, test, type Locator } from '@playwright/test';

import { goTo, openApp, scanDriveC } from './helpers';

const paint = (target: Locator) => target.evaluate((el) => getComputedStyle(el).backgroundColor);

test('contraste forzado de Windows: lo elegido se distingue y el gráfico conserva colores y patrones', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  await page.emulateMedia({ forcedColors: 'active', reducedMotion: 'reduce' });
  await scanDriveC(page, 'es');
  await expect(page.locator('html')).toHaveAttribute('data-patterns', 'on');

  const here = page.locator('.rail-view[aria-current="page"]');
  const other = page.locator('.rail-view:not([aria-current="page"])').first();
  expect(await paint(here)).not.toBe(await paint(other));

  const games = page.locator('.stow-seg[data-category="games"]');
  const system = page.locator('.stow-seg[data-category="system"]');
  expect(await paint(games)).not.toBe(await paint(system));
  expect(await games.evaluate((el) => getComputedStyle(el).backgroundImage)).not.toBe('none');

  await goTo(page, 2);
  const views = page.locator('.explorer-bar .segmented button');
  await expect(views.first()).toBeVisible();
  expect(await paint(views.nth(0))).not.toBe(await paint(views.nth(1)));

  await goTo(page, 5);
  const patterns = page.getByRole('checkbox', { name: 'Patrones además del color' });
  await expect(patterns).toBeChecked();
  await expect(patterns).toBeDisabled();
});

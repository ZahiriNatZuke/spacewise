import { expect, test } from '@playwright/test';

import { goTo, openApp, scanDriveC } from './helpers';

// REQ-001 to REQ-003 of 0.8.0: what changed on the drive is in Summary, not in History.
for (const scheme of ['light', 'dark'] as const) {
  test(`what has changed shows in Summary after a scan and opens the map (${scheme})`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openApp(page, { lang: 'es', scheme });
    const changes = page.getByRole('region', { name: 'Qué ha cambiado' });
    await scanDriveC(page, 'es');
    await expect(changes).toBeVisible();
    await expect(changes.getByRole('listitem')).toHaveCount(5);

    // Red for what grew, green for what shrank (a11y.spec.ts checks the contrast).
    const color = (dir: string) =>
      changes
        .locator(`.usage-delta[data-dir="${dir}"]`)
        .first()
        .evaluate((el) => getComputedStyle(el).color);
    expect(await color('up')).not.toBe(await color('down'));
    await changes.scrollIntoViewIfNeeded();
    await page.screenshot({ path: `test-results/changes-${scheme}.png`, fullPage: true });

    // The keyboard reaches a folder and opens it on the map.
    await changes.getByRole('button').first().focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('.explorer-crumbs')).toContainText('Juegos');

    await goTo(page, 5);
    await expect(page.getByRole('heading', { name: 'Cuánto se ha llenado' })).toBeVisible();
    await expect(changes).toHaveCount(0);
  });
}

test('what has changed fits in a small window', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  await openApp(page, { lang: 'es', scheme: 'dark' });
  await scanDriveC(page, 'es');
  const changes = page.getByRole('region', { name: 'Qué ha cambiado' });
  await changes.scrollIntoViewIfNeeded();
  const clipped = await page
    .locator('.content')
    .evaluate((el) => el.scrollWidth > el.clientWidth + 1);
  expect(clipped).toBe(false);
  await page.screenshot({ path: 'test-results/changes-small.png' });
});

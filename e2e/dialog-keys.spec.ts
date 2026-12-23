import { expect, test, type Page } from '@playwright/test';

import { openApp } from './helpers';

// audit-0-8-1, REQ-044: with a dialog open the keyboard stays with it, wherever the focus fell.

const dialog = (page: Page) => page.getByRole('dialog');
const inside = (page: Page) =>
  page.evaluate(() => document.activeElement?.closest('[role="dialog"]') !== null);

/** The dialog that offers the new version: it has text to click and two buttons. */
async function openDialog(page: Page) {
  await openApp(page, { update: '1.2.0' });
  await expect(dialog(page)).toBeVisible();
}

test('a click on the text of a dialog keeps Escape and Tab working', async ({ page }) => {
  await openDialog(page);
  await dialog(page).locator('.dialog-body p').first().click();
  for (let i = 0; i < 4; i += 1) {
    await page.keyboard.press('Tab');
    expect(await inside(page)).toBe(true);
  }
  await dialog(page).locator('.dialog-body p').first().click();
  await page.keyboard.press('Escape');
  await expect(dialog(page)).toHaveCount(0);
});

test('with the focus on body, Tab comes back in and Escape closes', async ({ page }) => {
  await openDialog(page);
  await page.mouse.click(5, 100);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('Shift+Tab');
  expect(await inside(page)).toBe(true);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press('Escape');
  await expect(dialog(page)).toHaveCount(0);
});

test('Alt+number does not change the section behind a dialog', async ({ page }) => {
  await openDialog(page);
  const settings = page.getByRole('heading', { name: 'Settings', level: 1 });
  await page.keyboard.press('Alt+6');
  await expect(dialog(page)).toBeVisible();
  await expect(settings).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Alt+6');
  await expect(settings).toBeVisible();
});

import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { LANGUAGES } from '../src/i18n/languages';
import { openApp } from './helpers';
import { frames, misfits, size, SIZES } from './sizes';

const panel = (page: Page) => page.locator('.help-panel');

for (const { code } of LANGUAGES) {
  test(`${code}: every topic is read whole at every size`, async ({ page }) => {
    await page.setViewportSize(size(SIZES[3]));
    await openApp(page, { lang: code });
    await page.keyboard.press('F1');
    await page.locator('.help-back').click();
    const wrong: string[] = [];
    const topics = await page.locator('.help-topics button').allTextContents();
    expect(topics.length).toBeGreaterThan(8);
    for (const topic of [null, ...topics.keys()]) {
      if (topic !== null) await page.locator('.help-topics button').nth(topic).click();
      for (const dims of SIZES) {
        await page.setViewportSize(size(dims));
        await frames(page);
        const at = `${topic === null ? 'index' : topics[topic]} ${dims.join('x')}`;
        wrong.push(...(await misfits(page, '.help-panel')).map((what) => `${at}: ${what}`));
        const fits = await panel(page).evaluate((el) => {
          const box = el.getBoundingClientRect();
          const body = el.querySelector('.help-body')!;
          body.scrollTop = body.scrollHeight;
          const end = body.lastElementChild!.getBoundingClientRect().bottom;
          const below = body.getBoundingClientRect().bottom;
          body.scrollTop = 0;
          return (
            box.left >= 0 &&
            box.right <= window.innerWidth &&
            box.bottom <= window.innerHeight &&
            body.clientHeight > 80 &&
            end <= below + 1
          );
        });
        if (!fits) wrong.push(`${at}: the panel does not fit`);
      }
      if (topic !== null) await page.locator('.help-back').click();
    }
    expect(wrong).toEqual([]);
  });
}

test('F1 opens the topic of the screen, closes it and gives the focus back', async ({ page }) => {
  await openApp(page, { lang: 'es' });
  const history = page.locator('.rail-view').nth(4);
  await history.click();
  await page.keyboard.press('F1');
  await expect(panel(page).locator('h3')).toHaveText('Historial');
  await page.keyboard.press('F1');
  await expect(panel(page)).toHaveCount(0);
  await expect(history).toBeFocused();
  await page.getByRole('button', { name: 'Ayuda', exact: true }).click();
  await expect(panel(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(panel(page)).toHaveCount(0);
  // Nothing of this left the app.
  expect(await page.evaluate(() => window.__mockCalls?.())).not.toContain('open_link');
});

test('the search ignores accents and opens the topic by keyboard', async ({ page }) => {
  await openApp(page, { lang: 'es' });
  await page.keyboard.press('F1');
  await panel(page).locator('input').fill('ANALISIS');
  await expect(panel(page).getByRole('status')).toContainText('temas');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(panel(page).locator('h3')).toBeFocused();
});

for (const scheme of ['light', 'dark'] as const) {
  test(`${scheme}: the help passes axe`, async ({ page }) => {
    await openApp(page, { lang: 'es', scheme });
    await page.keyboard.press('F1');
    const scan = () => new AxeBuilder({ page }).include('.help-panel').analyze();
    const topic = await scan();
    await page.locator('.help-back').click();
    const index = await scan();
    expect(
      [...topic.violations, ...index.violations].map((v) => `${v.id}: ${v.nodes[0]?.html}`),
    ).toEqual([]);
  });
}

test('the help never opens over a dialog, and Escape closes it from the screen too', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  const button = page.getByRole('button', { name: 'Ayuda', exact: true });
  await button.click();
  await expect(panel(page)).toBeVisible();
  await page.locator('.rail-view').nth(4).focus();
  await page.keyboard.press('Escape');
  await expect(panel(page)).toHaveCount(0);
  // Any modal dialog counts: it is recognised by its role, not by which one it is.
  await page.evaluate(() => {
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('aria-modal', 'true');
    document.body.append(dialog);
  });
  await button.click();
  await page.keyboard.press('F1');
  await expect(panel(page)).toHaveCount(0);
});

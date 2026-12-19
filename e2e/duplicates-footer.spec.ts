import { expect, test, type Page } from '@playwright/test';

import { goTo, openApp, scanDriveC } from './helpers';

/** Distancia del pie a los bordes visibles del panel que se desplaza. */
async function footerGaps(page: Page) {
  return page.evaluate(() => {
    const panel = document.querySelector<HTMLElement>('.content')!;
    const foot = document.querySelector('.duplicates-footer')!.getBoundingClientRect();
    const box = panel.getBoundingClientRect();
    return {
      below: Math.round(box.top + panel.clientHeight - foot.bottom),
      left: Math.round(foot.left - box.left),
      right: Math.round(box.left + panel.clientWidth - foot.right),
    };
  });
}

const FLUSH = { below: 0, left: 0, right: 0 };

async function openDuplicates(page: Page) {
  await openApp(page, { lang: 'es', scheme: 'dark' });
  await scanDriveC(page, 'es');
  await goTo(page, 4);
  await page.getByRole('button', { name: 'Buscar', exact: true }).click();
  await expect(page.locator('.duplicates-footer')).toBeVisible();
}

test.describe('pie de Duplicados', () => {
  test('con la lista más larga que la ventana queda pegado a los bordes al desplazarse', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 810, height: 400 });
    await openDuplicates(page);
    for (const group of await page.locator('.duplicates-group > summary').all()) {
      await group.click();
    }
    const room = await page.evaluate(() => {
      const panel = document.querySelector('.content')!;
      return panel.scrollHeight - panel.clientHeight;
    });
    expect(room, 'la lista no llena la ventana').toBeGreaterThan(100);
    for (const part of [0, 0.5, 1]) {
      await page.evaluate(
        (top) => document.querySelector('.content')!.scrollTo(0, top),
        room * part,
      );
      expect(await footerGaps(page), `desplazado al ${part * 100} %`).toEqual(FLUSH);
    }
  });

  test('con pocos grupos queda abajo del todo, y ahí sale el resultado del envío', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 1400 });
    await openDuplicates(page);
    expect(await footerGaps(page)).toEqual(FLUSH);
    const group = page.locator('.duplicates-group').first();
    await group.locator('summary').click();
    await group.locator('input[type="checkbox"]:enabled').last().check();
    const foot = page.locator('.duplicates-footer');
    await foot.getByRole('button').click();
    await expect(foot.getByRole('status')).toBeVisible();
    expect(await footerGaps(page)).toEqual(FLUSH);
  });
});

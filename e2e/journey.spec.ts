import { expect, test } from '@playwright/test';

import { goTo, mockCalls, openApp, scanDriveC, text } from './helpers';

test('recorrido principal: escanear, explorar, vista previa sin confirmar y ajustes', async ({
  page,
}) => {
  await openApp(page);
  await scanDriveC(page);
  expect(await mockCalls(page)).toContain('start_scan');

  // Explorador: tres niveles y vuelta por migas y por Backspace.
  await goTo(page, 2);
  const crumbs = page.getByRole('navigation', { name: 'Path' }).getByRole('button');
  await expect(crumbs).toHaveCount(1);
  for (let level = 1; level <= 3; level += 1) {
    await page.locator('.explorer-block:not([aria-disabled])').first().dispatchEvent('click');
    await expect(crumbs).toHaveCount(level + 1);
  }
  await crumbs.nth(1).click();
  await expect(crumbs).toHaveCount(2);
  await page.locator('.explorer-block:not([aria-disabled])').first().dispatchEvent('click');
  await expect(crumbs).toHaveCount(3);
  await page.locator('.explorer-block').first().focus();
  await page.keyboard.press('Backspace');
  await expect(crumbs).toHaveCount(2);
  await page.keyboard.press('Backspace');
  await expect(crumbs).toHaveCount(1);

  // Vista previa: abrir y cerrar sin confirmar no ejecuta nada.
  await goTo(page, 3);
  await page.getByRole('button', { name: text.en.preview }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  const calls = await mockCalls(page);
  expect(calls).toContain('build_preview');
  for (const forbidden of ['run_cleanup', 'dry_run', 'empty_recycle_bin']) {
    expect(calls).not.toContain(forbidden);
  }

  // Limpieza simulada: no toca nada y muestra el banner.
  await page.getByRole('button', { name: text.en.preview }).click();
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Simulate (touches nothing)' })
    .click();
  await expect(page.getByText('Simulation: nothing was touched.')).toBeVisible();
  expect(await mockCalls(page)).not.toContain('run_cleanup');

  // Ajustes.
  await goTo(page, 4);
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  await page.getByRole('button', { name: 'Check now' }).click();
  await expect(page.getByText(/latest version|new version/i)).toBeVisible();
});

import { expect, test } from '@playwright/test';

import {
  confirmScreen,
  crumbButtons,
  enterBlock,
  goTo,
  mockCalls,
  openApp,
  scanDriveC,
  text,
} from './helpers';

test('recorrido principal: analizar, explorar, confirmar sin limpiar, simular y ajustes', async ({
  page,
}) => {
  await openApp(page);
  await scanDriveC(page);
  expect(await mockCalls(page)).toContain('start_scan');

  // Explorador: tres niveles y vuelta por migas y por Backspace.
  await goTo(page, 2);
  const crumbs = crumbButtons(page);
  await expect(crumbs).toHaveCount(1);
  for (let level = 1; level <= 3; level += 1) {
    await enterBlock(page);
    await expect(crumbs).toHaveCount(level + 1);
  }
  await crumbs.nth(1).click();
  await expect(crumbs).toHaveCount(2);
  await enterBlock(page);
  await expect(crumbs).toHaveCount(3);
  await page.locator('.explorer-block').first().focus();
  await page.keyboard.press('Backspace');
  await expect(crumbs).toHaveCount(2);
  await page.keyboard.press('Backspace');
  await expect(crumbs).toHaveCount(1);

  // Confirmar: abrir y volver no ejecuta nada.
  await goTo(page, 3);
  await page.getByRole('button', { name: text.en.next, exact: true }).click();
  const confirm = confirmScreen(page);
  await expect(confirm.getByRole('heading', { level: 1 })).toHaveText(text.en.confirmTitle);
  // Simular lo comprueba y sigue sin tocar nada.
  await confirm
    .getByRole('button', { name: /^Details of/ })
    .first()
    .click();
  await confirm.getByRole('button', { name: text.en.simulate }).first().click();
  await expect(confirm.getByText(/Nothing was deleted\./)).toBeVisible();
  await confirm.getByRole('button', { name: text.en.back }).click();
  await expect(confirm).toBeHidden();
  const calls = await mockCalls(page);
  expect(calls).toContain('build_preview');
  for (const forbidden of ['run_cleanup', 'empty_recycle_bin']) {
    expect(calls).not.toContain(forbidden);
  }

  // Ajustes.
  await goTo(page, 6);
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  await page.getByRole('button', { name: 'Check now' }).click();
  await expect(page.getByText(/latest version|new version/i)).toBeVisible();
});

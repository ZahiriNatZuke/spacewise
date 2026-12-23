import { expect, test, type Page } from '@playwright/test';

import { explorerDetail, goTo, openApp, scanDriveC, text } from './helpers';

// REQ-045 (0.9.0): when the focused element is removed or disabled, the focus goes to a place that
// makes sense instead of falling to <body>. Everything here is done with the keyboard.

async function press(page: Page, name: string | RegExp) {
  await page.getByRole('button', { name, exact: typeof name === 'string' }).focus();
  await page.keyboard.press('Enter');
}

async function openSettings(page: Page) {
  await goTo(page, 6);
  await expect(page.getByRole('heading', { name: 'Ajustes', level: 1 })).toBeVisible();
}

test('starting an analysis leaves the focus on «Cancel»', async ({ page }) => {
  await openApp(page, { lang: 'es', holdscan: true });
  await page.locator('.rail-item', { hasText: /\(C:\)/ }).click();
  await press(page, text.es.scan);
  await expect(page.getByRole('button', { name: 'Cancelar análisis' })).toBeFocused();
});

test('opening, cancelling, saving and deleting a scheduled task keep the focus', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  await scanDriveC(page, 'es');
  await goTo(page, 3);
  await press(page, text.es.schedule);
  const create = page.getByRole('button', { name: text.es.newTask, exact: true });
  const formTitle = page.getByRole('heading', { name: text.es.formNew });

  await press(page, text.es.newTask);
  await expect(formTitle).toBeFocused();
  await press(page, 'Cancelar');
  await expect(create).toBeFocused();

  await press(page, text.es.newTask);
  await press(page, 'Guardar');
  await expect(create).toBeFocused();

  const edit = page.getByRole('button', { name: 'Editar', exact: true });
  await press(page, 'Editar');
  await expect(page.getByRole('heading', { name: 'Editar tarea programada' })).toBeFocused();
  await press(page, 'Cancelar');
  await expect(edit).toBeFocused();

  await press(page, 'Borrar');
  await press(page, 'Sí, borrar');
  await expect(page.getByRole('heading', { name: 'Limpieza programada', level: 1 })).toBeFocused();
});

test('adding and removing an exclusion returns to the field', async ({ page }) => {
  await openApp(page, { lang: 'es' });
  await openSettings(page);
  const field = page.getByRole('textbox', { name: 'Ruta o patrón' });
  await field.fill('C:\\cache');
  await field.press('Enter');
  await expect(page.getByRole('button', { name: /^Quitar/ })).toBeVisible();
  await expect(field).toBeFocused();
  await press(page, /^Quitar/);
  await expect(page.getByRole('button', { name: /^Quitar/ })).toHaveCount(0);
  await expect(field).toBeFocused();
});

// Coming back from «small items» is covered in src/features/explorer/Explorer.test.tsx: the simulator
// never groups small items (its views carry no `others`).

test('sending from the map panel moves the focus to what happened', async ({ page }) => {
  await openApp(page, { lang: 'es' });
  await scanDriveC(page, 'es');
  await openSettings(page);
  await page.getByRole('checkbox', { name: 'Activar el modo experto' }).check();
  await expect(page.locator('.expert-banner')).toBeVisible();
  await goTo(page, 2);
  const detail = explorerDetail(page);
  const send = detail.getByRole('button', { name: 'Enviar a la Papelera' });
  // The first folder of the list that the expert mode can send.
  const rows = detail.locator('.explorer-detail-list button');
  await expect(rows.first()).toBeVisible();
  for (let i = 0; i < (await rows.count()) && !(await send.isVisible()); i += 1) {
    await rows.nth(i).click();
  }
  await send.focus();
  await page.keyboard.press('Enter');
  await expect(detail.locator('[data-focus="recycled"]')).toBeFocused();
});

// REQ-052: a link-looking button that stands alone is at least 24 px tall.
test('the standalone link buttons are 24 px tall', async ({ page }) => {
  await openApp(page, { lang: 'es' });
  await scanDriveC(page, 'es');
  await goTo(page, 5);
  const table = page.getByRole('button', { name: 'Ver como tabla' }).first();
  await expect(table).toBeVisible();
  expect((await table.boundingBox())!.height).toBeGreaterThanOrEqual(24);
  await page.locator('.rail-item', { hasText: 'Acerca de' }).click();
  const license = page.getByRole('button', { name: 'Leer la licencia' });
  await expect(license).toBeVisible();
  expect((await license.boundingBox())!.height).toBeGreaterThanOrEqual(24);
});

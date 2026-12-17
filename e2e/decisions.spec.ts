import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';

import {
  enterBlock,
  expandRows,
  explorerDetail,
  goTo,
  mockCalls,
  openApp,
  scanDriveC,
  text,
} from './helpers';

test('barra de título propia: zona de arrastre, tres botones con nombre y foco visible', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  const bar = page.locator('header.titlebar');
  await expect(bar).toBeVisible();
  await expect(bar.locator('[data-tauri-drag-region]').first()).toBeVisible();
  for (const name of ['Minimizar', 'Maximizar', 'Cerrar']) {
    await expect(bar.getByRole('button', { name })).toBeVisible();
  }
  // Con el teclado se llega a los botones y el foco se ve.
  await bar.getByRole('button', { name: 'Minimizar' }).focus();
  await expect(bar.getByRole('button', { name: 'Minimizar' })).toBeFocused();
  const outline = await bar
    .getByRole('button', { name: 'Minimizar' })
    .evaluate((el) => getComputedStyle(el).outlineStyle);
  expect(outline).not.toBe('none');
  await page.keyboard.press('Tab');
  await expect(bar.getByRole('button', { name: 'Maximizar' })).toBeFocused();
  // En el mock web pulsar no hace nada ni rompe la app.
  await bar.getByRole('button', { name: 'Cerrar' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
});

test('«Abrir Configuración» llama a open_settings con el simulador', async ({ page }) => {
  await openApp(page, { lang: 'es' });
  await scanDriveC(page, 'es');
  await goTo(page, 3);
  // El botón vive en el detalle desplegable de su fila.
  await expect(page.getByRole('button', { name: 'Abrir Configuración' })).toHaveCount(0);
  await expandRows(page);
  const open = page.getByRole('button', { name: 'Abrir Configuración' });
  await expect(open).toHaveCount(1);
  await open.click();
  await expect.poll(() => mockCalls(page)).toContain('open_settings');
  // «Qué se pierde» sale del contrato.
  await expect(page.getByText(/Se pierden archivos temporales sin usar/).first()).toBeVisible();
});

test('portable: no hay programación y el borrado de datos dice que no toca las tareas', async ({
  page,
}) => {
  await openApp(page, { lang: 'es', portable: true });
  await goTo(page, 5);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(text.es.settings);
  await page.getByRole('button', { name: text.es.groups[2] }).click();
  await page.getByRole('button', { name: text.es.deleteData }).click();
  await expect(page.getByRole('dialog')).toContainText('No se tocan las tareas programadas');
  await page.keyboard.press('Escape');
  await goTo(page, 3);
  await page.getByRole('button', { name: text.es.schedule }).click();
  await expect(page.locator('.sched')).toContainText('necesita la versión instalada');
  await expect(page.getByRole('button', { name: text.es.newTask })).toHaveCount(0);
});

test('patrones de daltonismo: apagados por defecto, el interruptor los activa en barras y mapa', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  await scanDriveC(page, 'es');
  const html = page.locator('html');
  await expect(html).not.toHaveAttribute('data-patterns', 'on');
  const seg = page.locator('.stow-seg[data-category="games"], .stow-seg[data-category="apps"]');
  const plain = await seg.first().evaluate((el) => getComputedStyle(el).backgroundImage);
  expect(plain).toBe('none');

  await goTo(page, 5);
  const toggle = page.getByRole('checkbox', { name: 'Patrones además del color' });
  await expect(toggle).not.toBeChecked();
  await toggle.check();
  await expect(html).toHaveAttribute('data-patterns', 'on');

  // Axe con el interruptor activo, en Ajustes.
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);

  await goTo(page, 1);
  const patterned = await page
    .locator(
      '.stow-seg[data-category]:not([data-category="free"]):not([data-category="unaccounted"])',
    )
    .first()
    .evaluate((el) => getComputedStyle(el).backgroundImage);
  expect(patterned).not.toBe('none');
  await goTo(page, 2);
  await expect(page.locator('.explorer-block').first()).toBeAttached();
  await expect(page.locator('svg.explorer-svg pattern[id*="-cat-"]').first()).toBeAttached();
  const { violations: explorer } = await new AxeBuilder({ page }).analyze();
  expect(explorer.map((v) => v.id)).toEqual([]);
});

test('Explorar: «Añadir a la limpieza» marca la carpeta y abre Limpieza con su fila desplegada', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  await scanDriveC(page, 'es');
  await goTo(page, 2);
  // En el mock, `Users > usuario > carpeta-00` (nodo 3) coincide con el candidato 2 (revisar, sin marcar).
  const block = (name: string) => `.explorer-block[aria-label^="${name},"]`;
  const open = async () => {
    await enterBlock(page, block('Users'));
    await expect(page.locator('.explorer-crumbs')).toContainText('Users');
    await enterBlock(page, block('usuario'));
    await expect(page.locator('.explorer-crumbs')).toContainText('usuario');
    await page.locator(block('carpeta-00')).first().focus();
    await page.keyboard.press('Space');
  };
  await open();
  const add = explorerDetail(page).getByRole('button', { name: 'Añadir a la limpieza' });
  await expect(add).toBeVisible();
  // Se alcanza con el teclado.
  await add.focus();
  await expect(add).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Limpiar Windows (C:)');
  const row = (id: number) => page.locator(`.clean-row:has([data-cand-id="${id}"])`);
  await expect(row(2)).toBeVisible();
  await expect(row(2).locator('.clean-open')).toHaveAttribute('aria-expanded', 'true');
  // En el mock su herramienta es de versión desconocida: no cuenta hasta darle permiso (0.4.1).
  const box = row(2).getByRole('checkbox').first();
  await expect(box).toBeDisabled();
  await row(2)
    .getByRole('button', { name: /^Dar permiso a / })
    .click();
  await expect(box).toBeEnabled();
  await expect(box).toBeChecked();
  // Otra fila sin añadir sigue sin marcar.
  await expect(row(3).getByRole('checkbox').first()).not.toBeChecked();
  // De vuelta en Explorar, el panel dice que ya está.
  await goTo(page, 2);
  await open();
  await expect(explorerDetail(page)).toContainText('Ya está en la limpieza');
});

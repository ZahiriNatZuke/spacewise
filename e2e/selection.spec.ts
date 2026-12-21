import { expect, test, type Page } from '@playwright/test';

import {
  confirmScreen,
  enterBlock,
  expandRows,
  explorerDetail,
  goTo,
  openApp,
  scanDriveC,
  text,
} from './helpers';

// 0.7.1: el texto de la interfaz no se selecciona y lleva la flecha; solo lo que sirve para copiar
// se selecciona, con cursor de texto. Se mide el estilo calculado de cada elemento con texto.
const ALLOWED = [
  'textarea',
  'input',
  'code',
  'pre',
  '.selectable',
  "[role='alert']",
  '.settings-error',
  '.duplicates-error',
  '.crash-error',
].join(', ');

/** Elementos con texto propio que se pueden seleccionar o ponen cursor de texto sin estar en la lista. */
async function strays(page: Page, where: string): Promise<string[]> {
  const found = await page.evaluate((allowed) => {
    const out: string[] = [];
    for (const el of document.querySelectorAll<HTMLElement>('body *')) {
      const own = [...el.childNodes].some(
        (node) => node.nodeType === Node.TEXT_NODE && node.textContent!.trim() !== '',
      );
      if (!own && !(el instanceof HTMLInputElement) && !(el instanceof HTMLTextAreaElement))
        continue;
      const style = getComputedStyle(el);
      const selects = style.userSelect !== 'none';
      const textCursor = style.cursor === 'text';
      if (!selects && !textCursor) continue;
      const allowed_ =
        el.closest(allowed) !== null && el.closest('button, label, summary, a') === null;
      const field = el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement;
      if (allowed_ || field) continue;
      const label = (el.textContent ?? '').trim().slice(0, 40);
      out.push(
        `<${el.tagName.toLowerCase()} class="${el.className}"> ${label} (${style.userSelect}, ${style.cursor})`,
      );
    }
    return out;
  }, ALLOWED);
  return found.map((line) => `${where}: ${line}`);
}

function selectable(page: Page, selector: string) {
  return page
    .locator(selector)
    .first()
    .evaluate(
      (el) => {
        const style = getComputedStyle(el);
        return `${style.userSelect} ${style.cursor}`;
      },
      undefined,
      { timeout: 15_000 },
    );
}

test('solo se selecciona lo que sirve para copiar, en todas las pantallas', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await openApp(page, { lang: 'es', tools: true, cloud: true });
  const wrong: string[] = [];
  wrong.push(...(await strays(page, 'inicio')));
  await scanDriveC(page, 'es');
  for (const view of [1, 2, 3, 4, 5, 6, 7] as const) {
    await goTo(page, view);
    await page.waitForTimeout(400);
    wrong.push(...(await strays(page, `vista ${view}`)));
  }

  // Un título y el texto suelto llevan la flecha y no se seleccionan.
  await goTo(page, 1);
  expect(await selectable(page, 'main h1')).toBe('none default');

  // El detalle del mapa: la ruta sí, con su botón de copiar.
  await goTo(page, 2);
  // Dentro de una carpeta, sin nada elegido, el detalle es esa carpeta y dice su ruta.
  await enterBlock(page);
  await expect(page.locator('.explorer-detail-path')).toBeVisible({ timeout: 15_000 });
  expect(await selectable(page, '.explorer-detail-path .untrusted')).toBe('text text');
  await expect(explorerDetail(page).getByRole('button', { name: 'Copiar ruta' })).toBeVisible();
  wrong.push(...(await strays(page, 'detalle del mapa')));

  // Limpieza desplegada: las rutas sueltas sí, las de una casilla no.
  await goTo(page, 3);
  await expandRows(page);
  wrong.push(...(await strays(page, 'limpieza desplegada')));

  // Duplicados: la ruta va en la casilla que la marca; no se selecciona y lleva la mano.
  await goTo(page, 4);
  await page.getByRole('button', { name: 'Buscar', exact: true }).click();
  await expect(page.locator('.duplicates-footer')).toBeVisible();
  for (const group of await page.locator('.duplicates-group > summary').all()) await group.click();
  await expect(page.locator('.duplicates-path .untrusted').first()).toBeVisible();
  expect(await selectable(page, '.duplicates-path .untrusted')).toMatch(/^none /);
  wrong.push(...(await strays(page, 'duplicados')));
  await goTo(page, 3);

  // Confirmar, con los detalles de un comando abiertos: el comando se selecciona.
  await page.getByRole('button', { name: text.es.next, exact: true }).click();
  const confirm = confirmScreen(page);
  await expect(confirm.getByRole('heading', { level: 1 })).toHaveText(text.es.confirmTitle);
  await confirm
    .getByRole('button', { name: /^Detalles de/ })
    .first()
    .click();
  await expect(confirm.locator('dd code').first()).toBeAttached();
  expect(await selectable(page, '.clean.confirm dd code')).toBe('text text');
  wrong.push(...(await strays(page, 'confirmar')));

  // Un error se selecciona para copiarlo; su botón «Reintentar» no, y lleva la mano.
  await page.evaluate(() => window.__mockFail?.('get_recommendations', 'Failed'));
  await page.locator('.rail-item', { hasText: /\(D:\)/ }).click();
  await goTo(page, 3);
  await page.locator('.rail-item', { hasText: /\(C:\)/ }).click();
  const failure = page.locator('[role="alert"]', {
    hasText: 'No se pudo leer qué se puede limpiar.',
  });
  await expect(failure).toBeVisible();
  expect(await selectable(page, '[role="alert"]:has-text("No se pudo leer")')).toBe('text text');
  const retry = failure.getByRole('button', { name: 'Reintentar' });
  expect(await retry.evaluate((el) => getComputedStyle(el).userSelect)).toBe('none');
  expect(await retry.evaluate((el) => getComputedStyle(el).cursor)).toBe('pointer');
  wrong.push(...(await strays(page, 'limpieza con error')));
  await page.evaluate(() => window.__mockHeal?.());
  await retry.click();
  await expect(page.locator('.clean-row').first()).toBeVisible();

  // Los botones llevan la mano; un campo de texto se selecciona y pone su cursor.
  expect(await selectable(page, '.rail-item')).toBe('none pointer');
  await goTo(page, 6);
  const field = page.locator('main input[type="text"], main input[type="search"]').first();
  await expect(field).toBeAttached();
  expect(await field.evaluate((el) => getComputedStyle(el).userSelect)).toBe('text');

  // Ayuda: el código se selecciona.
  await page.keyboard.press('F1');
  await expect(page.locator('.help-panel')).toBeVisible();
  wrong.push(...(await strays(page, 'ayuda')));

  // Acerca de: versión y compilación de Windows se copian.
  await page.keyboard.press('Escape');
  await goTo(page, 7);
  await expect(page.locator('.about')).toBeVisible();
  expect(await selectable(page, '.about .settings-hint .selectable')).toBe('text text');

  // Arrastrar sobre un título no marca nada.
  await goTo(page, 1);
  const box = (await page.locator('main h1').first().boundingBox())!;
  await page.mouse.move(box.x + 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 2, box.y + box.height / 2, { steps: 5 });
  await page.mouse.up();
  expect(await page.evaluate(() => window.getSelection()?.toString() ?? '')).toBe('');

  expect(wrong).toEqual([]);
});

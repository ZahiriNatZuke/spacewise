import { expect, test, type Page } from '@playwright/test';

import { confirmScreen, expandRows, goTo, openApp, scanDriveC, text } from './helpers';

// 0.4.2: en una ventana enorme varias pantallas, y sobre todo sus estados vacíos, de error y de
// espera, dejaban una franja sin usar a la derecha.
const WIDE = { width: 2560, height: 1440 };
/** Margen de la pantalla, la barra de desplazamiento y el redondeo. */
const SLACK = 48;

async function expectFullWidth(page: Page, where: string) {
  const gap = await page.evaluate(() => {
    const main = document.querySelector('main')!;
    const right = main.getBoundingClientRect().right;
    // Hasta dónde llega el contenido de la pantalla: sus bloques, no lo que esté oculto.
    const edges = Array.from(main.querySelectorAll<HTMLElement>(':scope > *, :scope > * > *'))
      .filter((el) => el.offsetParent !== null && !el.classList.contains('visually-hidden'))
      .map((el) => el.getBoundingClientRect())
      .filter((box) => box.width > 1 && box.height > 1)
      .map((box) => box.right);
    return Math.round(right - Math.max(...edges));
  });
  expect(gap, `${where}: franja vacía a la derecha`).toBeLessThanOrEqual(SLACK);
}

const driveItem = (page: Page, letter: string) =>
  page.locator('.rail-item', { hasText: new RegExp(`\\(${letter}:\\)`) });

test.describe('ventana enorme (2560x1440)', () => {
  test.use({ viewport: WIDE });

  test('todas las pantallas llegan al borde derecho, también sin análisis y con error', async ({
    page,
  }) => {
    await openApp(page, { lang: 'es', scheme: 'dark', cloud: true });
    for (const view of [1, 2, 3, 4, 5, 6] as const) {
      await goTo(page, view);
      await expectFullWidth(page, `sin análisis, vista ${view}`);
    }
    await goTo(page, 1);
    await scanDriveC(page, 'es');
    await goTo(page, 2);
    await expect(page.locator('.explorer-bar')).toBeVisible();
    await expectFullWidth(page, 'explorar');

    await driveItem(page, 'D').click();
    await goTo(page, 3);
    await expectFullWidth(page, 'limpieza de un disco sin analizar');
    await page.evaluate(() => window.__mockFail?.('get_recommendations', 'Failed'));
    await driveItem(page, 'C').click();
    await expect(page.getByText('No se pudo leer qué se puede limpiar.')).toBeVisible();
    await expectFullWidth(page, 'limpieza con error');
    await page.evaluate(() => window.__mockHeal?.());
    await page.getByRole('button', { name: 'Reintentar' }).click();
    await expect(page.locator('.clean-row').first()).toBeVisible();
    await expectFullWidth(page, 'limpieza');

    await page.getByRole('button', { name: text.es.next, exact: true }).click();
    await expect(confirmScreen(page)).toBeVisible();
    await expectFullWidth(page, 'revisar');
    await page
      .locator('.clean-foot')
      .getByRole('button', { name: /^Limpiar/ })
      .click();
    await expect(page.getByRole('button', { name: 'Dejarlo ahí por ahora' })).toBeVisible();
    await expectFullWidth(page, 'resultado');
    await page.getByRole('button', { name: 'Dejarlo ahí por ahora' }).click();
    await page.getByRole('button', { name: text.es.schedule }).click();
    await expect(page.getByRole('button', { name: text.es.newTask })).toBeVisible();
    await expectFullWidth(page, 'programar');
    await goTo(page, 5);
    await expectFullWidth(page, 'historial');
    await goTo(page, 6);
    await expectFullWidth(page, 'ajustes');
    await page.locator('.rail-item', { hasText: 'Google Drive' }).click();
    await expectFullWidth(page, 'nube');
  });

  test('Limpieza ocupa todo el ancho mientras se analiza', async ({ page }) => {
    await openApp(page, { lang: 'es', holdscan: true });
    await driveItem(page, 'C').click();
    await page.getByRole('button', { name: text.es.scan }).click();
    await goTo(page, 3);
    await page.evaluate(() => window.__mockProgress?.());
    await expect(page.getByRole('progressbar').first()).toBeVisible();
    await expectFullWidth(page, 'analizando');
    // La tabla «Lo más grande hasta ahora» no se parte entre columnas.
    expect(
      await page.evaluate(
        () =>
          Array.from(document.querySelectorAll('main *')).filter(
            (el) => getComputedStyle(el).columnCount !== 'auto',
          ).length,
      ),
    ).toBe(0);
  });

  for (const width of [1500, 1920, 2560]) {
    test(`desplegar filas no mueve nada de columna (${width} px)`, async ({ page }) => {
      await page.setViewportSize({ width, height: 1200 });
      await openApp(page, { lang: 'es' });
      await scanDriveC(page, 'es');
      await goTo(page, 3);
      await expect(page.locator('.clean-row').first()).toBeVisible();
      const places = () =>
        page.evaluate(() =>
          Array.from(
            document.querySelectorAll<HTMLElement>('.clean-body section, .clean-more'),
          ).map((el) => Math.round(el.getBoundingClientRect().left)),
        );
      const before = await places();
      expect(new Set(before).size).toBeGreaterThan(1);
      await expandRows(page);
      expect(await places()).toEqual(before);
    });
  }
});

test('alternar C y D en Limpieza no da error, no salta al Resumen y conserva los colores', async ({
  page,
}) => {
  await openApp(page, { lang: 'es' });
  for (const letter of ['C', 'D']) {
    await driveItem(page, letter).click();
    await page.getByRole('button', { name: text.es.scan }).click();
    await expect(page.getByRole('button', { name: text.es.recs })).toBeVisible();
  }
  await goTo(page, 3);
  for (const letter of ['C', 'D', 'D', 'C', 'C', 'D', 'C']) {
    await driveItem(page, letter).click();
    await expect(page.locator('main h1')).toContainText(`${letter}:`);
    await expect(page.locator('main h1')).toContainText('Limpiar');
    await expect(page.locator('.clean-row').first()).toBeVisible();
    await expect(page.getByText('No se pudo leer qué se puede limpiar.')).toHaveCount(0);
  }
  // Los colores de cada disco están en Resumen; la minibarra del riel es de un solo color.
  for (const letter of ['C', 'D'] as const) {
    await goTo(page, 1);
    await driveItem(page, letter).click();
    await expect(driveItem(page, letter)).toHaveAttribute('aria-pressed', 'true');
    await expect(page.locator('.content .stow-seg[data-category]').first()).toBeVisible();
    await expect(driveItem(page, letter).locator('.rail-mini i')).toHaveCount(1);
  }
});

test('D analizado, C cancelado varias veces: al volver, los dos siguen con su resumen', async ({
  page,
}) => {
  await openApp(page, { lang: 'es', holdscan: true });
  for (const letter of ['C', 'D']) {
    await driveItem(page, letter).click();
    await page.getByRole('button', { name: text.es.scan }).click();
    await expect(page.getByRole('progressbar').first()).toBeVisible();
    await page.evaluate(() => window.__mockFinish?.('completed'));
    await expect(page.getByRole('button', { name: text.es.recs })).toBeVisible();
  }
  for (const letter of ['C', 'D', 'C']) {
    await driveItem(page, letter).click();
    await page
      .getByRole('button', { name: /^Analizar/ })
      .first()
      .click();
    await expect(page.getByRole('progressbar').first()).toBeVisible();
    await page.evaluate(() => window.__mockFinish?.('cancelled'));
    await expect(page.getByRole('button', { name: text.es.recs })).toBeVisible();
  }
  for (const letter of ['D', 'C']) {
    await driveItem(page, letter).click();
    await expect(page.getByRole('button', { name: text.es.recs })).toBeVisible();
    await expect(page.locator('.content .stow-seg[data-category]').first()).toBeVisible();
  }
});

for (const width of [1000, 1280, 1600, 2560]) {
  test(`programar: mismo aire a los dos lados de cada filete y nada cambia de sitio (${width} px)`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 1400 });
    await openApp(page, { lang: 'es', scheme: 'dark' });
    await scanDriveC(page, 'es');
    await goTo(page, 3);
    await page.getByRole('button', { name: text.es.schedule }).click();
    await page.getByRole('button', { name: text.es.newTask }).click();
    const form = page.locator('.sched-form');
    await expect(form).toBeVisible();
    const measure = () =>
      form.evaluate((el) => {
        const box = (e: Element) => e.getBoundingClientRect();
        const blocks = Array.from(el.querySelectorAll('.sched-col > *'));
        const air = blocks.map((block) => [
          Math.round(box(block.firstElementChild!).top - box(block).top),
          Math.round(box(block).bottom - box(block.lastElementChild!).bottom),
        ]);
        return {
          air: air.flat(),
          lefts: blocks.map(
            (block) =>
              `${block.querySelector('legend, label')?.textContent}@${Math.round(box(block).left)}`,
          ),
          tops: Array.from(el.querySelectorAll('.sched-col')).map((col) =>
            Math.round(box(col).top),
          ),
        };
      });
    const first = await measure();
    const steps = [
      () => form.getByRole('radio', { name: 'Cada día' }).check(),
      () => form.getByRole('radio', { name: 'Días elegidos' }).check(),
      () => form.getByRole('radio', { name: 'Limpiar', exact: true }).check(),
      () => form.getByText('Ajustar', { exact: true }).click(),
      () => form.getByRole('checkbox', { name: /Saltar una limpieza/ }).uncheck(),
      () => form.getByRole('checkbox', { name: /Saltar una limpieza/ }).check(),
    ];
    for (const step of steps) {
      await step();
      const now = await measure();
      // Un pixel de diferencia es el propio filete.
      expect(Math.max(...now.air) - Math.min(...now.air), now.air.join(', ')).toBeLessThanOrEqual(
        1,
      );
      for (const at of now.lefts)
        expect([...first.lefts, ...now.lefts.filter((l) => l.startsWith('Días@'))]).toContain(at);
      if (width >= 1400) expect(now.tops[0]).toBe(now.tops[1]);
    }
    await form.getByText('Ajustar', { exact: true }).click();
    await page.screenshot({ path: `test-results/programar-${width}.png` });
    await form.getByRole('button', { name: 'Elegir la hora en un panel' }).click();
    await page.screenshot({ path: `test-results/programar-hora-${width}.png` });
  });
}

test('Historial: abrir una limpieza o exportar no mueve la otra columna', async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 1400 });
  await openApp(page, { lang: 'es', scheme: 'dark' });
  await scanDriveC(page, 'es');
  await goTo(page, 5);
  const usage = page.getByRole('heading', { name: 'Cuánto se ha llenado' });
  const place = async () => {
    const box = (await usage.boundingBox())!;
    return [Math.round(box.x), Math.round(box.y)];
  };
  await expect(usage).toBeVisible();
  const before = await place();
  for (const open of await page.getByRole('button', { name: /^Ver elementos/ }).all()) {
    await open.scrollIntoViewIfNeeded();
  }
  await page
    .getByRole('button', { name: /^Ver elementos/ })
    .first()
    .click();
  await page.getByRole('button', { name: 'Exportar registro…' }).click();
  await expect(page.locator('.history-export [role=status]')).toBeVisible();
  await page.locator('main').evaluate((el) => el.scrollTo(0, 0));
  expect(await place()).toEqual(before);
  await page.locator('.run-bars summary').first().click();
  expect(await place()).toEqual(before);
  await page.screenshot({ path: 'test-results/historial-2560.png' });
});

test('Ajustes: una sola pantalla; el índice lleva a cada grupo y sigue la lectura', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await openApp(page, { lang: 'es' });
  await page.getByRole('button', { name: 'Ajustes' }).click();
  const index = page.getByRole('navigation', { name: 'Grupos de ajustes' });
  const current = index.locator('[aria-current]');
  await expect(current).toHaveText('General');
  for (const name of ['Avanzado', 'Qué se limpia', 'General']) {
    await index.getByRole('button', { name }).click();
    await expect(current).toHaveText(name);
    await expect(page.getByRole('heading', { level: 2, name })).toBeInViewport();
  }
  await page.mouse.move(800, 400);
  await page.mouse.wheel(0, 5000);
  await expect(current).toHaveText('Avanzado');
  await expect(index).toBeInViewport();
  await page.mouse.wheel(0, -5000);
  await expect(current).toHaveText('General');
});

test('Ajustes en una ventana alta: el índice marca el grupo pulsado', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 1000 });
  await openApp(page, { lang: 'es' });
  await page.getByRole('button', { name: 'Ajustes' }).click();
  const index = page.getByRole('navigation', { name: 'Grupos de ajustes' });
  for (const name of ['Qué se limpia', 'Avanzado', 'Qué se limpia', 'General']) {
    await index.getByRole('button', { name }).click();
    // El aviso de desplazamiento llega después del clic: dos cuadros y se mira.
    await page.evaluate(
      () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))),
    );
    await expect(index.locator('[aria-current]')).toHaveText(name);
  }
});

test('Historial con contraste forzado: las barras se ven', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' });
  await openApp(page, { lang: 'es' });
  await page.getByRole('button', { name: 'Historial' }).click();
  const bar = page.locator(".runs-legend [data-part='freed']");
  await expect(bar).toBeVisible();
  const [fill, behind] = await bar.evaluate((el) => [
    getComputedStyle(el).backgroundColor,
    getComputedStyle(document.body).backgroundColor,
  ]);
  expect(fill).not.toBe(behind);
});

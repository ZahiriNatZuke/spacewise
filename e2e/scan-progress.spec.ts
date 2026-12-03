import { expect, test } from '@playwright/test';

import { openApp, type Lang } from './helpers';

const GIB = 1024 ** 3;
/** Si se define, la prueba guarda capturas de la pantalla de escaneo en esa carpeta. */
const SHOTS = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env
  .SPACEWISE_SHOTS_DIR;

for (const scheme of ['light', 'dark'] as const) {
  test(`escaneo en curso: barra en vivo, estado y carpetas mayores (${scheme})`, async ({
    page,
  }) => {
    const lang: Lang = 'es';
    await page.setViewportSize({ width: 1280, height: 800 });
    await openApp(page, { lang, scheme, holdscan: true });
    await page.locator('.rail-item', { hasText: /(D:)/ }).click();
    await page.getByRole('button', { name: 'Escanear este disco' }).click();
    // D: ocupa 431 GiB en el simulador; 275 GiB analizados son el 63 %.
    await expect(page.getByRole('button', { name: 'Cancelar análisis' })).toBeVisible();
    await page.evaluate((g) => {
      window.__mockProgress?.({
        allocated_bytes: 275 * g,
        entries: 612905,
        directories: 40000,
        elapsed_ms: 41_000,
        categories: [212 * g, 41 * g, 0, 0, 6 * g, 9 * g, 7 * g, 0],
        top: [
          { name: 'Juegos', allocated_bytes: 212 * g, category: 'games' },
          { name: 'Fotos', allocated_bytes: 71 * g, category: 'personal' },
          { name: 'Instaladores', allocated_bytes: 41 * g, category: 'apps' },
          { name: 'Temp', allocated_bytes: 9 * g, category: 'cache' },
        ],
      });
    }, GIB);

    const bar = page.getByRole('progressbar');
    await expect(bar).toHaveAttribute('aria-valuenow', '63');
    await expect(page.getByText(/^D:.Juegos$/)).toBeVisible();
    await expect(page.getByText(/572[\s\u00a0.]?905 archivos/)).toBeVisible();
    await expect(page.getByText(/^Lleva 0:0\d$/)).toBeVisible();
    await expect(page.getByText('Escaneando… 63 %')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Qué se puede liberar' })).toHaveCount(0);
    if (SHOTS !== undefined) {
      await page.screenshot({
        path: `${SHOTS}/escaneo-${scheme === 'light' ? 'claro' : 'oscuro'}.png`,
      });
    }

    await page.getByRole('button', { name: 'Cancelar análisis' }).click();
    expect(await page.evaluate(() => window.__mockCalls?.() ?? [])).toContain('cancel_scan');
  });
}

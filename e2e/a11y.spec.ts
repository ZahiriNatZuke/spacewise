import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import {
  confirmScreen,
  expandRows,
  explorerDetail,
  goTo,
  openApp,
  scanDriveC,
  text,
  type Lang,
} from './helpers';

const TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'];

/** Se acumulan todas las violaciones de una pasada para verlas juntas, y se falla al final. */
const found: string[] = [];

async function audit(page: Page, where: string) {
  // El foco o la animación a medias no deben contar: se espera a que la vista esté quieta.
  await page.waitForTimeout(150);
  const { violations } = await new AxeBuilder({ page }).withTags(TAGS).analyze();
  for (const v of violations) {
    for (const n of v.nodes) {
      found.push(
        `[${where}] ${v.id} (${v.impact ?? '?'}) ${n.target.join(' ')} :: ${(n.failureSummary ?? '').replace(/\s+/g, ' ')}`,
      );
    }
  }
  for (const role of await muteFocusable(page)) {
    found.push(`[${where}] focusable without a name (${role})`);
  }
}

/**
 * Roles of what can take the focus and has no accessible name, as the screen reader gets it from
 * the browser. axe does not ask a name of `status` or `alert`, which take none from their text.
 */
async function muteFocusable(page: Page): Promise<string[]> {
  const cdp = await page.context().newCDPSession(page);
  const { nodes } = await cdp.send('Accessibility.getFullAXTree');
  await cdp.detach();
  const value = (v: { value?: unknown } | undefined) => String(v?.value ?? '').trim();
  return nodes
    .filter(
      (n) =>
        !n.ignored &&
        n.properties?.some((p) => p.name === 'focusable' && p.value.value === true) === true &&
        !['RootWebArea', 'generic', 'main'].includes(value(n.role)) &&
        value(n.name) === '',
    )
    .map((n) => value(n.role));
}

const COMBOS: ReadonlyArray<readonly [Lang, 'light' | 'dark']> = [
  ['es', 'light'],
  ['es', 'dark'],
  ['en', 'light'],
  ['en', 'dark'],
];

for (const [lang, scheme] of COMBOS) {
  test(`accesibilidad (axe): todas las pantallas y sus diálogos en ${lang} con tema ${scheme}`, async ({
    page,
  }) => {
    found.length = 0;
    const label = `${lang}/${scheme}`;
    await openApp(page, { lang, scheme, update: '9.9.9', cloud: true, tools: true });

    // Diálogo de actualización (REQ-052), abierto al arrancar.
    const update = page.getByRole('dialog');
    await expect(update).toBeVisible();
    await audit(page, `${label} diálogo de actualización`);
    await page.keyboard.press('Escape');
    await expect(update).toBeHidden();

    await audit(page, `${label} resumen sin escanear`);
    await scanDriveC(page, lang);
    await audit(page, `${label} resumen con resultados`);

    await goTo(page, 2);
    await expect(page.locator('.explorer-block').first()).toBeAttached();
    await audit(page, `${label} explorador (mosaico)`);
    await page.locator('.explorer-block').first().focus();
    await page.keyboard.press('Space');
    await expect(explorerDetail(page).locator('.explorer-detail-name')).toHaveText('Juegos');
    await audit(page, `${label} explorador con una carpeta elegida`);
    await page.locator('.explorer-bar .segmented button').nth(1).click();
    await audit(page, `${label} explorador (anillos)`);

    await goTo(page, 3);
    await expandRows(page);
    await audit(page, `${label} limpieza: elegir`);
    await page.getByRole('button', { name: text[lang].next, exact: true }).click();
    const confirm = confirmScreen(page);
    await expect(confirm).toBeVisible();
    await audit(page, `${label} limpieza: confirmar`);
    // Limpieza «real» (simulada por el mock) y diálogo de vaciar la Papelera.
    await confirm.locator('.clean-foot .btn-primary').click();
    await expect(page.locator('.cleanup[data-step="result"]')).toBeVisible();
    await audit(page, `${label} limpieza: resultado`);
    await page.getByRole('button', { name: text[lang].emptyBin }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await audit(page, `${label} confirmar vaciar la Papelera`);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
    await page.locator('.cleanup .clean-go').click();
    await page.getByRole('button', { name: text[lang].schedule }).click();
    await page.getByRole('button', { name: text[lang].newTask }).click();
    await expect(page.locator('.sched')).toContainText(text[lang].formNew);
    await audit(page, `${label} formulario de tarea programada`);

    await goTo(page, 5);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await audit(page, `${label} historial`);

    await goTo(page, 6);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(text[lang].settings);
    for (const group of text[lang].groups) {
      await page.getByRole('button', { name: group, exact: true }).click();
      await audit(page, `${label} ajustes: ${group}`);
    }
    await page.getByRole('button', { name: text[lang].deleteData }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await audit(page, `${label} confirmar borrado de datos`);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();

    await goTo(page, 7);
    await expect(page.locator('.about')).toBeVisible();
    await audit(page, `${label} acerca de`);

    // Nube (REQ-028) y su mapa (REQ-029).
    await page.locator('.rail-item', { hasText: 'Google Drive' }).click();
    await audit(page, `${label} nube`);
    await page.getByRole('button', { name: text[lang].viewMap }).click();
    await expect(page.locator('.explorer-block').first()).toBeAttached();
    await audit(page, `${label} mapa de la nube`);
    expect(found).toEqual([]);
  });
}

for (const scheme of ['light', 'dark'] as const) {
  test(`accesibilidad (axe): limpieza en marcha y aviso de error con tema ${scheme}`, async ({
    page,
  }) => {
    found.length = 0;
    await openApp(page, { lang: 'es', scheme, crash: true, holdclean: true });
    const notice = page.getByRole('dialog');
    await expect(notice).toBeVisible();
    await audit(page, `${scheme} aviso de error`);
    await notice.locator('summary').click();
    await audit(page, `${scheme} aviso de error, informe a la vista`);
    await page.keyboard.press('Escape');
    await expect(notice).toBeHidden();

    await scanDriveC(page, 'es');
    await goTo(page, 3);
    await page.getByRole('button', { name: text.es.next, exact: true }).click();
    await confirmScreen(page).locator('.clean-foot .btn-primary').click();
    const top = page.locator('.run-top');
    await expect(top).toBeVisible();
    await audit(page, `${scheme} limpieza en marcha`);
    // La cabecera se queda a la vista aunque se baje (comentario del dueño).
    await page.setViewportSize({ width: 1000, height: 560 });
    await page.locator('.content').evaluate((e) => e.scrollTo(0, e.scrollHeight));
    await expect(top).toBeInViewport({ ratio: 1 });
    expect(found).toEqual([]);
  });
}

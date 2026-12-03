import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import {
  explorerDetail,
  goTo,
  openApp,
  reviewScreen,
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
}

const COMBOS: ReadonlyArray<readonly [Lang, 'light' | 'dark']> = [
  ['es', 'light'],
  ['es', 'dark'],
  ['en', 'light'],
  ['en', 'dark'],
];

for (const [lang, scheme] of COMBOS) {
  test(`accesibilidad (axe): cuatro vistas y diálogos en ${lang} con tema ${scheme}`, async ({
    page,
  }) => {
    found.length = 0;
    const label = `${lang}/${scheme}`;
    await openApp(page, { lang, scheme, update: '9.9.9' });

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
    await expect(explorerDetail(page).locator('li[data-on="true"]')).toBeVisible();
    await audit(page, `${label} explorador con detalle`);
    await page.locator('.explorer-modes button').nth(1).click();
    await audit(page, `${label} explorador (anillos)`);

    await goTo(page, 3);
    await expect(page.getByRole('button', { name: text[lang].preview })).toBeVisible();
    await audit(page, `${label} limpieza`);
    await page.getByRole('button', { name: text[lang].preview }).click();
    await expect(reviewScreen(page)).toBeVisible();
    await audit(page, `${label} revisar limpieza`);
    await reviewScreen(page).getByRole('button', { name: text[lang].simulate }).click();
    await expect(page.locator('#results-title')).toBeVisible();
    await audit(page, `${label} resultado de la simulación`);
    // Limpieza «real» (simulada por el mock) y diálogo de vaciar la Papelera.
    await page.getByRole('button', { name: text[lang].back }).click();
    await page.getByRole('button', { name: text[lang].preview }).click();
    await reviewScreen(page)
      .getByRole('button', { name: new RegExp(`^${text[lang].clean} `) })
      .click();
    await expect(page.locator('#results-title')).toBeVisible();
    await audit(page, `${label} resultado de la limpieza`);
    await page.getByRole('button', { name: text[lang].emptyBin }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await audit(page, `${label} confirmar vaciar la Papelera`);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();

    await goTo(page, 5);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(text[lang].settings);
    await audit(page, `${label} ajustes`);
    // Diálogo de borrar datos locales.
    await page.locator('.settings-section').last().getByRole('button').first().click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await audit(page, `${label} confirmar borrado de datos`);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
    await page.locator('.sched').getByRole('button', { name: text[lang].newTask }).click();
    await expect(page.locator('.sched')).toContainText(text[lang].formNew);
    await audit(page, `${label} formulario de tarea programada`);
    expect(found).toEqual([]);
  });
}

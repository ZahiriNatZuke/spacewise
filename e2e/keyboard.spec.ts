import { expect, test, type Page } from '@playwright/test';

import { crumbButtons, explorerDetail, openApp, text } from './helpers';

/** Avanza con Tab hasta que el foco cae en el elemento que cumple `match`; falla si no llega. */
async function tabTo(page: Page, match: (el: Element) => boolean, max = 80) {
  for (let i = 0; i < max; i += 1) {
    await page.keyboard.press('Tab');
    const hit = await page.evaluate(
      (source) =>
        (new Function('el', `return (${source})(el)`) as (e: Element) => boolean)(
          document.activeElement as Element,
        ),
      match.toString(),
    );
    if (hit) return;
  }
  throw new Error('el foco no llegó al elemento');
}

test('recorrido solo con teclado: saltar al contenido, escanear, explorar, limpiar y ajustes', async ({
  page,
}) => {
  await openApp(page);

  // El primer Tab cae en «Saltar al contenido» y Enter lleva el foco al contenido.
  await page.keyboard.press('Tab');
  await expect(page.locator('.skip-link')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('main')).toBeFocused();

  // Unidad C con teclado y escaneo.
  await page.locator('.rail-item').first().focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('.rail-item').first()).toHaveAttribute('aria-pressed', 'true');
  await tabTo(page, (el) => el.textContent === 'Scan this drive');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { name: text.en.recs })).toBeVisible();

  // Explorador: atajo, foco en el gráfico, flechas, Enter y Backspace.
  await page.keyboard.press('Alt+2');
  await expect(page.getByRole('heading', { name: 'Explore', level: 1 })).toBeVisible();
  await tabTo(page, (el) => el.classList.contains('explorer-block'));
  const crumbs = crumbButtons(page);
  await expect(crumbs).toHaveCount(1);
  await page.keyboard.press('ArrowRight');
  await expect(explorerDetail(page).locator('li[data-on="true"]')).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(crumbs).toHaveCount(2);
  await page.keyboard.press('Backspace');
  await expect(crumbs).toHaveCount(1);

  // Limpieza: casilla con Espacio, vista previa con Enter y cierre con Escape.
  await page.keyboard.press('Alt+3');
  await tabTo(page, (el) => el instanceof HTMLInputElement && el.type === 'checkbox');
  const box = page.locator(':focus');
  const before = await box.isChecked();
  await page.keyboard.press('Space');
  expect(await box.isChecked()).toBe(!before);
  await page.keyboard.press('Space');
  await tabTo(page, (el) => el.textContent === 'Review cleanup');
  await page.keyboard.press('Enter');
  // «Revisar limpieza» es una pantalla: el foco entra en su título y «Volver» deja el foco en el
  // botón que la abrió.
  const title = page.getByRole('heading', { name: 'Review cleanup', level: 1 });
  await expect(title).toBeFocused();
  await tabTo(page, (el) => el.textContent === 'Back to the list');
  await page.keyboard.press('Enter');
  await expect(title).toBeHidden();
  await expect(page.getByRole('button', { name: 'Review cleanup' })).toBeFocused();

  // Ajustes: el cambio de idioma con teclado.
  await page.keyboard.press('Alt+5');
  await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
  await page.getByRole('group', { name: 'Language' }).locator('button[lang="es"]').focus();
  await page.keyboard.press('Space');
  await expect(page.getByRole('heading', { name: 'Ajustes', level: 1 })).toBeVisible();
});

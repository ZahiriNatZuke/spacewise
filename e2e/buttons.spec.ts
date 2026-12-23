import { expect, test } from '@playwright/test';

import { goTo, openApp } from './helpers';

// REQ-003 (0.5.0): el texto de un botón va centrado en su caja. Se mide lo pintado, no el CSS: la
// fuente y el redondeo a píxeles no se ven en las medidas del DOM. Se escribe una «H», que no baja
// de la línea ni lleva tilde, y se compara el hueco de arriba con el de abajo.
for (const scale of [1, 1.25, 1.5]) {
  test(`el texto de los botones va centrado a escala ${scale}`, async ({ browser }) => {
    const context = await browser.newContext({
      baseURL: 'http://localhost:1420',
      deviceScaleFactor: scale,
      viewport: { width: 1280, height: 900 },
    });
    const page = await context.newPage();
    await openApp(page, { lang: 'es', scheme: 'dark' });
    const off: string[] = [];
    let measured = 0;
    for (const view of [1, 3, 4, 5, 6, 7] as const) {
      await goTo(page, view);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(500);
      const buttons = page.locator('main button:visible:not(.link-btn):not(:has(*))');
      for (const button of await buttons.all()) {
        const name = (await button.innerText()).trim();
        if (name === '') continue;
        await button.scrollIntoViewIfNeeded();
        await button.evaluate((e) => {
          e.style.minWidth = `${e.getBoundingClientRect().width}px`;
          e.textContent = 'H';
        });
        const png = (await button.screenshot({ animations: 'disabled' })).toString('base64');
        const gap = await page.evaluate(async (src) => {
          const image = new Image();
          image.src = `data:image/png;base64,${src}`;
          await image.decode();
          const canvas = document.createElement('canvas');
          canvas.width = image.width;
          canvas.height = image.height;
          const context2d = canvas.getContext('2d')!;
          context2d.drawImage(image, 0, 0);
          const { data } = context2d.getImageData(0, 0, image.width, image.height);
          const light = (x: number, y: number) => {
            const k = (y * image.width + x) * 4;
            return data[k]! + data[k + 1]! + data[k + 2]!;
          };
          const middle = Math.floor(image.width / 2);
          const base = light(Math.floor(image.width * 0.25), Math.floor(image.height / 2));
          const inked = (y: number) => {
            for (let x = middle - 10; x < middle + 10; x++) {
              if (Math.abs(light(x, y) - base) > 180) return true;
            }
            return false;
          };
          // Los bordes del botón quedan fuera: se busca desde el centro hacia los lados.
          const center = Math.floor(image.height / 2);
          let top = center;
          let bottom = center;
          while (top > 0 && inked(top - 1)) top--;
          while (bottom < image.height - 1 && inked(bottom + 1)) bottom++;
          // El hueco se cuenta hasta donde acaba el relleno del botón: con escala fraccionaria la
          // captura trae además filas de fuera, y no las mismas arriba que abajo.
          const side = Math.floor(image.width * 0.25);
          const filled = (y: number) => Math.abs(light(side, y) - base) <= 12;
          let first = center;
          let last = center;
          while (first > 0 && filled(first - 1)) first--;
          while (last < image.height - 1 && filled(last + 1)) last++;
          return { above: top - first, below: last - bottom, ink: bottom - top };
        }, png);
        if (gap.ink < 4) continue;
        measured++;
        // 1 px de diferencia es medio píxel de desvío: lo mínimo cuando la altura no es divisible.
        // Con escala fraccionaria la propia caja cae entre dos píxeles y suma otro.
        if (Math.abs(gap.above - gap.below) > (scale === 1 ? 1 : 2)) {
          off.push(`${name}: ${gap.above} arriba, ${gap.below} abajo`);
        }
      }
    }
    expect(measured).toBeGreaterThan(10);
    expect(off).toEqual([]);
    await context.close();
  });
}

// 0.7.2: al pasar por «Cerrar», la X va blanca sobre el rojo en los dos temas, como en Windows.
for (const scheme of ['light', 'dark'] as const) {
  test(`la X de cerrar va blanca sobre el rojo en tema ${scheme}`, async ({ page }) => {
    await openApp(page, { lang: 'es', scheme });
    const close = page.locator('.titlebar-close');
    await close.hover();
    await expect(close).toHaveCSS('color', 'rgb(255, 255, 255)');
    await expect(close).toHaveCSS('background-color', 'rgb(196, 43, 28)');
  });
}

// audit-0-8-1, REQ-052: a button that confirms a deletion looks like one.
for (const scheme of ['light', 'dark'] as const) {
  test(`the button that empties the Recycle Bin is the danger one in ${scheme}`, async ({
    page,
  }) => {
    await openApp(page, { lang: 'es', scheme });
    await goTo(page, 3);
    await page.getByRole('button', { name: 'Vaciar la Papelera…' }).click();
    const empty = page.getByRole('dialog').getByRole('button', { name: 'Vaciar', exact: true });
    await expect(empty).toHaveClass('btn-danger');
    await expect(empty).toHaveCSS('height', '36px');
    await expect(empty).toHaveCSS('font-weight', '650');
  });
}

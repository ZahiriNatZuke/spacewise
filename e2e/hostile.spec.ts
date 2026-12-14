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

/** Rangos que `untrustedText` debe haber neutralizado (REQ-056); se construyen por número. */
const NEUTRALIZED: ReadonlyArray<readonly [number, number]> = [
  [0x0000, 0x0008],
  [0x000b, 0x001f],
  [0x007f, 0x009f],
  [0x200b, 0x200b],
  [0x200e, 0x200f],
  [0x2028, 0x2029],
  [0x202a, 0x202e],
  [0x2060, 0x2069],
  [0xfeff, 0xfeff],
];

const SCRIPT = '<script>window.__pwned=1</script>';

/** Nada se interpretó: ni se ejecutó código, ni hay nodos inyectados, ni caracteres bidi o de control crudos. */
async function expectInert(page: Page) {
  const report = await page.evaluate((ranges) => {
    const html = document.getElementById('root')?.innerHTML ?? '';
    const raw: number[] = [];
    for (const char of html) {
      const code = char.codePointAt(0) ?? 0;
      if (ranges.some(([from, to]) => code >= from && code <= to)) raw.push(code);
    }
    // El panel que se desplaza es `.content`, dentro de <main>.
    const main = document.querySelector('main .content');
    return {
      pwned: (window as { __pwned?: unknown }).__pwned,
      injected: document.querySelectorAll('#root img, #root script, #root iframe, #root [onerror]')
        .length,
      raw,
      mainOverflow: main === null ? 0 : main.scrollWidth - main.clientWidth,
      pageOverflow: document.documentElement.scrollWidth - window.innerWidth,
    };
  }, NEUTRALIZED);
  expect(report.pwned).toBeUndefined();
  expect(report.injected).toBe(0);
  expect(report.raw).toEqual([]);
  // Los nombres muy largos no rompen el diseño: sin desbordamiento horizontal.
  expect(report.mainOverflow).toBeLessThanOrEqual(0);
  expect(report.pageOverflow).toBeLessThanOrEqual(0);
}

test('nombres maliciosos: se ven como texto en resumen, explorador, su panel, limpieza y confirmar', async ({
  page,
}) => {
  const dialogs: string[] = [];
  page.on('dialog', async (d) => {
    dialogs.push(d.message());
    await d.dismiss();
  });
  await openApp(page, { hostile: true });
  await scanDriveC(page);

  // Resumen: los nombres que enseñe salen literales y no se interpretan.
  await expectInert(page);

  // Explorador: el aria-label y el panel de detalle llevan el nombre literal; los bidi, como marca visible.
  await goTo(page, 2);
  await enterBlock(page);
  const hostileBlock = page.locator(`.explorer-block[aria-label*="${SCRIPT}"]`).first();
  await expect(hostileBlock).toBeAttached();
  // El nombre de la pieza elegida sale en la cabecera del panel.
  const choose = async (block: typeof hostileBlock) => {
    await block.focus();
    await page.keyboard.press('Space');
  };
  await choose(hostileBlock);
  const tooltip = explorerDetail(page).locator('.explorer-detail-name');
  await expect(tooltip).toContainText(SCRIPT);
  await expectInert(page);
  const rlo = page.locator('.explorer-block[aria-label*="U+202E"]').first();
  await expect(rlo).toBeAttached();
  await choose(rlo);
  await expect(tooltip).toContainText('U+202E');
  const control = page.locator('.explorer-block[aria-label*="U+0007"]').first();
  await expect(control).toBeAttached();
  await choose(control);
  await expect(tooltip).toContainText('U+001B');
  await expectInert(page);

  // En anillos.
  await page.getByRole('button', { name: 'Rings' }).click();
  await expect(page.locator('.explorer-block').first()).toBeAttached();
  await expectInert(page);

  // Limpieza: elegir y confirmar.
  await goTo(page, 3);
  await expandRows(page);
  await expect(page.getByText(/<script>|<img src|\{\{constructor/).first()).toBeVisible();
  await expectInert(page);
  await page.getByRole('button', { name: text.en.next, exact: true }).click();
  const confirm = confirmScreen(page);
  await expect(confirm).toBeVisible();
  await expect(confirm.getByText(/<script>|<img src|\{\{constructor/).first()).toBeVisible();
  await expectInert(page);
  await confirm.getByRole('button', { name: text.en.back }).click();

  expect(dialogs).toEqual([]);
});

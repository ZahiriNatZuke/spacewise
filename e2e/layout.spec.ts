import { expect, test, type Page } from '@playwright/test';

import { confirmScreen, goTo, openApp, scanDriveC, text } from './helpers';

// La ventana nunca se desplaza: solo el panel de contenido. Si algo asoma por debajo (p. ej. un
// .visually-hidden posicionado respecto a la ventana), WebView2 pinta una segunda barra nativa.
async function expectNoDocumentScroll(page: Page, where: string) {
  await page.waitForTimeout(150);
  const size = await page.evaluate(() => ({
    height: document.documentElement.scrollHeight,
    width: document.documentElement.scrollWidth,
    innerHeight: window.innerHeight,
    innerWidth: window.innerWidth,
  }));
  expect(size.height, `${where}: document height`).toBeLessThanOrEqual(size.innerHeight);
  expect(size.width, `${where}: document width`).toBeLessThanOrEqual(size.innerWidth);
}

/** La franja del modo experto va encima del contenido, sin tapar nada (REQ-090). */
async function expectBannerAbove(page: Page, below: string, where: string) {
  const banner = await page.locator('.expert-banner').boundingBox();
  const next = await page.locator(below).first().boundingBox();
  expect(banner, `${where}: banner`).not.toBeNull();
  expect(next, `${where}: ${below}`).not.toBeNull();
  if (banner === null || next === null) return;
  expect(banner.y + banner.height, `${where}: banner overlaps ${below}`).toBeLessThanOrEqual(
    next.y,
  );
}

// 960x640 is the smallest size the window allows (tauri.conf.json `minWidth`/`minHeight`).
for (const [width, height] of [
  [960, 640],
  [1000, 700],
  [1280, 800],
] as const) {
  test(`solo el panel de contenido se desplaza (${width}x${height})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openApp(page, { lang: 'en', scheme: 'dark', cloud: true });
    await expectNoDocumentScroll(page, 'start');
    await scanDriveC(page, 'en');

    for (const expert of [false, true]) {
      const mode = expert ? 'expert' : 'normal';
      if (expert) {
        await goTo(page, 6);
        await page.getByRole('button', { name: text.en.groups[3] }).click();
        await page.getByRole('checkbox', { name: 'Turn on expert mode' }).check();
        await expect(page.locator('.expert-banner')).toBeVisible();
      }
      await goTo(page, 1);
      await expectNoDocumentScroll(page, `summary ${mode}`);
      await goTo(page, 2);
      await expect(page.locator('.explorer-bar')).toBeVisible();
      await expectNoDocumentScroll(page, `explore ${mode}`);
      if (expert) await expectBannerAbove(page, '.explorer-bar', `explore ${mode}`);
      await goTo(page, 3);
      await expectNoDocumentScroll(page, `cleanup ${mode}`);
      await page.getByRole('button', { name: text.en.next, exact: true }).click();
      const confirm = confirmScreen(page);
      await expect(confirm).toBeVisible();
      await expectNoDocumentScroll(page, `confirm ${mode}`);
      await confirm.getByRole('button', { name: text.en.back }).click();
      await expect(confirm).toBeHidden();
      await goTo(page, 5);
      await expectNoDocumentScroll(page, `history ${mode}`);
      await goTo(page, 6);
      for (const group of text.en.groups) {
        await page.getByRole('button', { name: group, exact: true }).click();
        await expectNoDocumentScroll(page, `settings ${group} ${mode}`);
      }
      await page.locator('.rail-item', { hasText: 'Google Drive' }).click();
      await expectNoDocumentScroll(page, `cloud ${mode}`);
    }
  });
}

test('la bienvenida del primer arranque cabe entera en la ventana mínima', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 640 });
  await page.goto('/?firstrun=1');
  const welcome = page.locator('.welcome');
  await expect(welcome.getByRole('heading', { name: 'Bienvenido a Spacewise' })).toBeVisible();
  await expectNoDocumentScroll(page, 'bienvenida 960x640');
  const box = await welcome.boundingBox();
  expect(box).not.toBeNull();
  if (box !== null) expect(box.y + box.height, 'la bienvenida se sale por abajo').toBeLessThan(640);
  await expect(page.locator('#splash')).toHaveCount(0);
  // The splash leaves with a view transition: wait for it to end before the picture.
  await page.waitForTimeout(600);
  await page.screenshot({ path: 'test-results/welcome-960.png' });
  await welcome.getByRole('button', { name: 'Ahora no' }).click();
  await expect(welcome).toHaveCount(0);
});

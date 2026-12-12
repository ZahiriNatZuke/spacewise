import { expect, test, type Page } from '@playwright/test';

import { goTo, openApp, reviewScreen, scanDriveC, text } from './helpers';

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

for (const [width, height] of [
  [1000, 700],
  [1280, 800],
] as const) {
  test(`solo el panel de contenido se desplaza (${width}x${height})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openApp(page, { lang: 'en', scheme: 'dark' });
    await expectNoDocumentScroll(page, 'start');
    await scanDriveC(page, 'en');

    for (const expert of [false, true]) {
      const mode = expert ? 'expert' : 'normal';
      if (expert) {
        await goTo(page, 5);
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
      await page.getByRole('button', { name: text.en.preview }).click();
      const review = reviewScreen(page);
      await expect(review).toBeVisible();
      await expectNoDocumentScroll(page, `review ${mode}`);
      await review.getByRole('button', { name: text.en.reviewBack }).click();
      await expect(review).toBeHidden();
      await goTo(page, 4);
      await expectNoDocumentScroll(page, `history ${mode}`);
      await goTo(page, 5);
      await expectNoDocumentScroll(page, `settings ${mode}`);
    }
  });
}

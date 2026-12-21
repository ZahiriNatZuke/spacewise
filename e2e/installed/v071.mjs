// Checks of 0.7.1 against the real app through CDP: the interface text is not selectable and keeps
// the arrow; what is useful to copy is selectable, and "Copy path" copies.
// The app is already running (launch-hidden.ps1) in a portable copy, so it never touches real data.
//   node e2e/installed/v071.mjs [port]
import { chromium } from '@playwright/test';

const SCAN_CAP = 8 * 60_000;
const browser = await chromium.connectOverCDP(`http://127.0.0.1:${process.argv[2] ?? '9333'}`);
const page = browser.contexts()[0].pages()[0];
const failures = [];
const check = (name, ok, detail = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : ` · ${detail}`}`);
  if (!ok) failures.push(name);
};
const style = (selector) =>
  page
    .locator(selector)
    .first()
    .evaluate((el) => `${getComputedStyle(el).userSelect} ${getComputedStyle(el).cursor}`);
const dragOver = async (selector) => {
  await page.evaluate(() => window.getSelection()?.removeAllRanges());
  const box = await page.locator(selector).first().boundingBox();
  await page.mouse.move(box.x + 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 2, box.y + box.height / 2, { steps: 6 });
  await page.mouse.up();
  return page.evaluate(() => window.getSelection()?.toString() ?? '');
};

try {
  page.setDefaultTimeout(8000);
  await page.waitForSelector('.rail');
  const later = page.locator('.welcome-actions button').nth(1);
  if (await later.isVisible().catch(() => false)) await later.click();
  // A new portable copy starts in the language of Windows: the names below are the Spanish ones.
  await page.keyboard.press('Alt+6');
  await page.locator('select:has(option[value="es"])').selectOption('es');
  await page.getByRole('heading', { level: 1, name: 'Ajustes' }).waitFor();

  check(
    'the body text is not selectable and keeps the arrow',
    (await style('body')) === 'none default',
  );
  await page.keyboard.press('Alt+1');
  check('a title is not selectable', (await style('main h1')) === 'none default');
  check('dragging over a title selects nothing', (await dragOver('main h1')) === '');
  check('dragging over the side bar selects nothing', (await dragOver('.rail-item')) === '');

  await page.keyboard.press('Alt+7');
  await page.locator('.about .settings-hint .selectable').first().waitFor();
  check(
    'About: the version is selectable',
    (await style('.about .settings-hint .selectable')) === 'text text',
  );
  const version = await dragOver('.about .settings-hint .selectable');
  check('About: dragging over the version selects it', /0\.7\.1/.test(version), version);

  await page.keyboard.press('Alt+1');
  const scan = page.getByRole('button', { name: 'Analizar ahora' });
  await scan.click();
  await page.getByRole('button', { name: 'Elegir qué limpiar' }).waitFor({ timeout: SCAN_CAP });
  await page.keyboard.press('Alt+2');
  await page
    .locator('.explorer-frame [data-moving]')
    .waitFor({ state: 'detached' })
    .catch(() => {});
  await page.locator('.explorer-block').first().dispatchEvent('dblclick');
  await page.locator('.explorer-detail-path .untrusted').waitFor();
  check(
    'Explore: the path is selectable',
    (await style('.explorer-detail-path .untrusted')) === 'text text',
  );
  check(
    'Explore: the name above it is not',
    (await style('.explorer-detail-name')) === 'none default',
  );
  // The clipboard of Windows is shared with whoever uses the computer: the copy is caught in the
  // page instead of overwriting theirs.
  await page.evaluate(() => {
    window.__copied = null;
    navigator.clipboard.writeText = async (value) => {
      window.__copied = value;
    };
  });
  await page.getByRole('button', { name: 'Copiar ruta' }).click();
  // The live region is always there: wait until it says something.
  const status = page.locator('.explorer-copy-note', { hasText: /\S/ });
  await status.waitFor();
  const shown = await page.locator('.explorer-detail-path .untrusted').innerText();
  const copied = await page.evaluate(() => window.__copied);
  check(
    'Explore: "Copy path" copies the whole path',
    (await status.innerText()).includes('Copiado') && copied === shown,
    String(copied),
  );

  await page.keyboard.press('F1');
  await page.locator('.help-panel').waitFor();
  const code = page.locator('.help-body code');
  if ((await code.count()) > 0)
    check('Help: code is selectable', (await style('.help-body code')) === 'text text');
  check('Help: its text is not', (await style('.help-body p')) === 'none default');
  await page.keyboard.press('Escape');
} catch (error) {
  check('the run finished', false, String(error));
} finally {
  await browser.close();
}
console.log(failures.length === 0 ? 'ALL OK' : `${failures.length} failed`);
process.exit(failures.length === 0 ? 0 : 1);

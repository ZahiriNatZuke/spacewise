// Checks of 0.7.0 against the real app through CDP: help, tour, languages and window placement.
// The app is already running (launch-hidden.ps1) in a portable copy, so it never touches real data.
//   node e2e/installed/v07.mjs <data folder of the copy> [port]
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

import { chromium } from '@playwright/test';

const data = process.argv[2];
const browser = await chromium.connectOverCDP(`http://127.0.0.1:${process.argv[3] ?? '9333'}`);
const page = browser.contexts()[0].pages()[0];
const failures = [];
const check = (name, ok, detail = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : ` · ${detail}`}`);
  if (!ok) failures.push(name);
};
const invoke = (command, args) =>
  page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);
const json = (name) =>
  existsSync(join(data, name)) ? JSON.parse(readFileSync(join(data, name), 'utf8')) : null;

try {
  page.setDefaultTimeout(8000);
  const problems = [];
  page.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
  page.on('pageerror', (e) => problems.push(e.message));
  await page.waitForSelector('.rail');
  const later = page.locator('.welcome-actions button').nth(1);
  if (await later.isVisible().catch(() => false)) await later.click();
  const { width, height, screenWidth } = await page.evaluate(() => ({
    width: innerWidth,
    height: innerHeight,
    screenWidth: screen.availWidth,
  }));
  check('the window fits the screen', width <= screenWidth && width >= 600, `${width}x${height}`);

  await page.keyboard.press('F1');
  await page.locator('.help-panel').waitFor();
  check('F1 opens the help', (await page.locator('.help-body p').count()) > 0);
  await page.keyboard.press('Escape');

  for (const [code, title] of [
    ['pt', 'Configurações'],
    ['fr', 'Paramètres'],
    ['it', 'Impostazioni'],
    ['en', 'Settings'],
    ['es', 'Ajustes'],
  ]) {
    await page.keyboard.press('Alt+6');
    await page.locator('select:has(option[value="es"])').selectOption(code);
    await page.getByRole('heading', { level: 1, name: title }).waitFor();
    await page.waitForTimeout(400);
    const old = code === 'es' || code === 'en';
    check(
      `${code}: saved so that 0.6 can still open the settings`,
      json('settings.json')?.language === (old ? code : 'en') &&
        (json('language.json') !== null) === !old,
      JSON.stringify(json('language.json')),
    );
    check(
      `${code}: the engine reads it back`,
      (await invoke('get_settings')).settings.language === code,
    );
  }

  const before = JSON.stringify([await invoke('get_settings'), json('settings.json')]);
  const stored = await page.evaluate(() => JSON.stringify({ ...localStorage }));
  await page.keyboard.press('F1');
  await page.locator('.help-foot button').first().click();
  const popover = page.locator('.driver-popover');
  await popover.waitFor();
  const seen = new Set();
  for (let guard = 0; guard < 80 && (await popover.isVisible()); guard++) {
    const step = `${await popover.locator('.driver-popover-title').innerText()} ${await popover.getAttribute('data-step')}`;
    seen.add(step);
    await page.locator('.driver-popover-next-btn').click();
    await page.waitForFunction((last) => {
      const box = document.querySelector('.driver-popover');
      const title = box?.querySelector('.driver-popover-title');
      if (box === null) return document.querySelector('.titlebar-example') === null;
      return `${title?.innerText} ${box.dataset.step}` !== last;
    }, step);
    await page.waitForTimeout(120);
  }
  check(
    'the tour goes to the end',
    !(await popover.isVisible()) && seen.size === 33,
    `${seen.size} steps`,
  );
  check(
    'the tour leaves the settings alone',
    JSON.stringify([await invoke('get_settings'), json('settings.json')]) === before,
  );
  check(
    'the tour leaves the profile alone',
    (await page.evaluate(() => JSON.stringify({ ...localStorage }))) === stored,
  );
  check('no errors in the console', problems.length === 0, problems.slice(0, 3).join(' | '));
} catch (error) {
  check('the run ends', false, String(error).split('\n')[0]);
} finally {
  await browser.close();
}
console.log(failures.length === 0 ? 'ALL OK' : `${failures.length} failed`);
process.exit(failures.length === 0 ? 0 : 1);

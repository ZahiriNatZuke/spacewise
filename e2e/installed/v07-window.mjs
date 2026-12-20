// Opens the portable copy several times and checks that the window keeps its place (REQ-009).
//   node e2e/installed/v07-window.mjs <Spacewise.exe of the copy> [port]
// Every launch goes through launch-hidden.ps1, so nothing shows up on the screen in use.
import { spawn } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

import { chromium } from '@playwright/test';

const exe = process.argv[2];
const port = process.argv[3] ?? '9333';
const data = join(dirname(exe), 'data');
const failures = [];
const check = (name, ok, detail = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : ` · ${detail}`}`);
  if (!ok) failures.push(name);
};
const saved = () =>
  existsSync(join(data, 'window.json'))
    ? JSON.parse(readFileSync(join(data, 'window.json'), 'utf8'))
    : null;

async function session(run) {
  const app = spawn(
    'pwsh',
    ['-NoProfile', '-File', join(import.meta.dirname, 'launch-hidden.ps1'), exe, port],
    { stdio: 'ignore' },
  );
  const ended = new Promise((done) => app.once('exit', done));
  let browser;
  for (let i = 0; i < 60 && browser === undefined; i++) {
    await sleep(250);
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch(() => undefined);
  }
  const page = browser.contexts()[0].pages()[0];
  await page.waitForSelector('.rail', { timeout: 15_000 });
  await sleep(500);
  const invoke = (command, args = {}) =>
    page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);
  const size = () => page.evaluate(() => [innerWidth, innerHeight]);
  await run({ page, invoke, size });
  await page
    .locator('.titlebar-controls .titlebar-window')
    .last()
    .evaluate((b) => b.click());
  const how = await Promise.race([ended, sleep(10_000).then(() => 'still open')]);
  check('it closes', how !== 'still open');
  await browser.close().catch(() => undefined);
}
const maximize = (page) => page.locator('.titlebar-controls .titlebar-window').nth(-2).click();

let first;
await session(async ({ size }) => {
  first = await size();
});
const normal = saved();
check('the place is written', normal !== null && !normal.maximized, JSON.stringify(normal));
await session(async ({ page, size }) => {
  check('it opens with the same size', String(await size()) === String(first), String(first));
  await maximize(page);
  await sleep(700);
  check('maximized is larger', (await size())[0] > first[0], String(await size()));
});
check(
  'maximized, with its normal size',
  saved().maximized && saved().width === normal.width,
  JSON.stringify(saved()),
);
await session(async ({ size }) => {
  check('it opens maximized', (await size())[0] > first[0], String(await size()));
});
check(
  'and the normal size is still there',
  saved().maximized && saved().width === normal.width,
  JSON.stringify(saved()),
);
await session(async ({ page }) => {
  await page.locator('.titlebar-controls .titlebar-window').nth(-3).click();
  await sleep(700);
});
check('minimized from maximized and closed, it stays maximized', saved().maximized);
await session(async ({ page, size, invoke }) => {
  await maximize(page);
  await sleep(700);
  check('restored to the first size', String(await size()) === String(first), String(await size()));
  await invoke('delete_local_data');
});
check('deleting the local data also forgets the place', saved() === null);
console.log(failures.length === 0 ? 'ALL OK' : `${failures.length} failed`);
process.exit(failures.length === 0 ? 0 : 1);

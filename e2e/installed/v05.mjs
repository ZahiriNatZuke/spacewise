// Checks of 0.5.0 against the real app through CDP: appearance, material, About and crash reports.
// The app is already running (launch-hidden.ps1), in a portable copy so it never touches real data.
//   node e2e/installed/v05.mjs [port]
import { chromium } from '@playwright/test';

const PORT = process.argv[2] ?? '9333';
const browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
const page = browser.contexts()[0].pages()[0];
const failures = [];
const check = (name, ok, detail = '') => {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : ` · ${detail}`}`);
  if (!ok) failures.push(name);
};
const invoke = (command, args) =>
  page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);
const material = () => page.evaluate(() => document.documentElement.dataset.material ?? 'solid');
const paints = () =>
  page.evaluate(() => ({
    body: getComputedStyle(document.body).backgroundColor,
    content: getComputedStyle(document.querySelector('.content-area')).backgroundColor,
  }));

try {
  page.setDefaultTimeout(15_000);
  await page.waitForSelector('.rail');
  const original = (await invoke('get_settings')).settings;
  const look = await invoke('get_appearance');
  check('Windows da su acento', /^#[0-9a-f]{6}$/.test(look.accent ?? ''), look.accent);
  console.log(`     material ${look.material}, bloqueado: ${look.blocked}`);

  for (const choice of ['mica', 'acrylic', 'solid']) {
    await invoke('set_settings', { settings: { ...original, material: choice } });
    const expected = look.blocked === null ? choice : 'solid';
    await page
      .waitForFunction(
        (m) => (document.documentElement.dataset.material ?? 'solid') === m,
        expected,
        { timeout: 5000 },
      )
      .catch(() => undefined);
    check(`material ${choice}: la página lo sigue`, (await material()) === expected);
    const { body, content } = await paints();
    const clear = body === 'rgba(0, 0, 0, 0)';
    check(`material ${choice}: marco y contenido`, clear === (expected !== 'solid'), content);
    check(`material ${choice}: el contenido es opaco`, !/rgba/.test(content), content);
    if (process.env.HOLD === choice) break;
  }

  const about = await invoke('get_about');
  check('Acerca de', /^\d+\.\d+\.\d+$/.test(about.version), JSON.stringify(about));
  const bad = await invoke('open_link', { link: 'https://example.com' }).then(
    () => 'abierto',
    () => 'rechazado',
  );
  check('una dirección no vale como enlace', bad === 'rechazado');

  const before = await invoke('get_crash_reports');
  check('hay servicio de informes en esta compilación', before.available === true);
  if (before.available && process.env.HOLD === undefined) {
    await invoke('record_ui_crash', { kind: 'error' });
    const dialog = page.getByRole('dialog');
    await dialog.waitFor();
    const { reports } = await invoke('get_crash_reports');
    const report = JSON.parse(reports[0].payload);
    check('el informe solo lleva los campos del contrato', Object.keys(report).length === 10);
    console.log(`     ${JSON.stringify(report)}`);
    await dialog.locator('summary').click();
    check(
      'el aviso enseña el informe exacto',
      (await dialog.locator('pre').first().textContent()) === reports[0].payload,
    );
    await dialog.getByRole('button').first().click();
    await dialog.waitFor({ state: 'hidden' });
    const after = await invoke('get_crash_reports');
    check('«No enviar nunca» borra lo pendiente', after.reports.length === 0);
    check('y queda guardado', after.permission === 'never');
  }
  if (process.env.HOLD === undefined) await invoke('set_settings', { settings: original });
} catch (error) {
  check('sin errores', false, String(error));
} finally {
  await browser.close();
}
console.log(failures.length === 0 ? 'TODO BIEN' : `FALLOS: ${failures.length}`);
process.exitCode = failures.length === 0 ? 0 : 1;

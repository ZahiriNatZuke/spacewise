// REQ-019 of the 0.8.1 review on the BUILT app: closing the window with a cleanup running asks with a
// native dialog; with nothing running it closes without asking. Same safety rules as journey.mjs:
//   - a throwaway copy of the executable with a `portable` file, so its data stays there;
//   - a test profile (TEMP, LOCALAPPDATA, APPDATA and USERPROFILE), so the rules only see folders
//     made by this script;
//   - nothing is cleaned before checking that everything chosen is inside that profile, and at the
//     end only what this script sent is removed from the Recycle Bin.
// The app runs on a hidden desktop; close-window.ps1 closes its window and answers the dialog there.
// Usage: node e2e/installed/close.mjs [--app=<Spacewise.exe>] [--drive=D] [--files=20000]
// Output: target/installed-close/report.json and screenshots.

import { execFileSync, spawn } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { join, resolve } from 'node:path';

import { chromium } from '@playwright/test';

const arg = (name) =>
  (process.argv.find((a) => a.startsWith(`--${name}=`)) ?? '').slice(name.length + 3);
const ROOT = resolve(import.meta.dirname, '..', '..');
const SOURCE = resolve(arg('app') || join(ROOT, 'target', 'release', 'spacewise.exe'));
const DRIVE = (arg('drive') || ROOT.slice(0, 1)).toUpperCase();
const FILES = Number(arg('files') || 20_000);
const OUT = join(ROOT, 'target', 'installed-close');
const BOX = join(OUT, 'caja');
const APP = join(BOX, 'app', 'Spacewise.exe');
const DATA = join(BOX, 'app', 'data');
const HOME = join(BOX, 'perfil');
const LOCAL = join(HOME, 'AppData', 'Local');
const TEMP = join(LOCAL, 'Temp');
const DUMPS = join(LOCAL, 'CrashDumps');
const BIG = join(TEMP, 'prueba-grande');
const SIGNALS = join(BOX, 'signals');
const PORT = 9335;
const SCAN_CAP = 6 * 60_000;
const STAY = 'Seguir limpiando';
const STOP = 'Parar y cerrar';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const check = (ok, message) => {
  if (!ok) throw new Error(message);
};
const quote = (text) => `'${text.replaceAll("'", "''")}'`;
const ps = (script, timeout = 60_000) =>
  execFileSync(
    'pwsh',
    ['-NoProfile', '-NonInteractive', '-Command', `$ErrorActionPreference='Stop'; ${script}`],
    { encoding: 'utf8', timeout },
  ).trim();

/** Closes only the copy of this script, never another Spacewise. */
function stopCopy() {
  ps(
    `Get-CimInstance Win32_Process -Filter "Name='Spacewise.exe'" | Where-Object ExecutablePath -eq ${quote(APP)} | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }`,
  );
}

/** Processes still tied to this run: the copy, its WebView2 and the PowerShell helpers. */
function leftovers() {
  return ps(
    `@(Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -ne $PID -and ($_.ExecutablePath -eq ${quote(APP)} -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like ${quote(`*${BOX}*`)}) -or ($_.Name -eq 'pwsh.exe' -and ($_.CommandLine -like ${quote(`*${BOX}*`)} -or $_.CommandLine -like '*close-window.ps1*'))) } | ForEach-Object { $_.Name + ':' + $_.ProcessId }) -join ','`,
  );
}

/** What in the Recycle Bin came from the test profile; with `remove`, removes it (and only that). */
function ownInBin(remove = false) {
  const script = `
$n = 0
foreach ($i in @((New-Object -ComObject Shell.Application).Namespace(10).Items())) {
  $from = [string]$i.ExtendedProperty('System.Recycle.DeletedFrom')
  if ($from.StartsWith(${quote(HOME)}, 'OrdinalIgnoreCase')) {
    $n++
    ${remove ? `$r = $i.Path; $m = Join-Path (Split-Path $r) ((Split-Path $r -Leaf) -replace '^\\$R', '$I'); if ((Split-Path $r -Leaf) -like '$R*') { Remove-Item -LiteralPath $r -Recurse -Force; Remove-Item -LiteralPath $m -Force -ErrorAction SilentlyContinue }` : ''}
  }
}
$n`;
  return Number(ps(script, 600_000));
}

const report = [];
let browser = null;
let page = null;
const consoleErrors = [];

/** Each case starts from scratch, so one that fails does not skip the others. */
async function step(name, cap, fn) {
  const t0 = Date.now();
  let timer;
  const entry = { name, result: 'PASA', note: '' };
  try {
    entry.note =
      (await Promise.race([
        fn(),
        new Promise((_, no) => {
          timer = setTimeout(() => no(new Error(`más de ${cap / 1000} s`)), cap);
        }),
      ])) ?? '';
  } catch (error) {
    entry.result = 'FALLA';
    entry.note = String(error.message ?? error).slice(0, 1500);
    entry.visible = (
      await page
        ?.locator('body')
        .innerText({ timeout: 5000 })
        .catch(() => '')
    )?.slice(0, 1500);
    await page
      ?.screenshot({ path: join(OUT, `fallo-${report.length + 1}.png`), timeout: 5000 })
      .catch(() => {});
  } finally {
    clearTimeout(timer);
    await leave();
  }
  entry.seconds = Math.round((Date.now() - t0) / 100) / 10;
  report.push(entry);
  console.log(`${entry.result.padEnd(8)} ${name} (${entry.seconds} s) ${entry.note}`);
}

/** Lets go of the debugging channel and closes the copy if the case left it open. */
async function leave() {
  await browser?.close().catch(() => {});
  browser = null;
  page = null;
  stopCopy();
  await sleep(2000);
}

const button = (name, exact = true) => page.getByRole('button', { name, exact });
const disk = () =>
  page.locator('nav.rail .rail-disk', { hasText: new RegExp(`\\(${DRIVE}:\\)|^${DRIVE}:`) });
// Position in the rail: 0 summary, 2 cleanup, 4 history, 5 settings.
const go = async (index) => {
  await page.locator('nav.rail .rail-view').nth(index).click();
  await sleep(300);
};
const cleanupStep = () => page.locator('.cleanup').getAttribute('data-step', { timeout: 5000 });

/** A folder with `count` small files and three crash dumps, all 20 days old. */
function prepare(count = 0) {
  check(existsSync(SOURCE), `no existe ${SOURCE}`);
  rmSync(BOX, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  for (const dir of [join(BOX, 'app'), SIGNALS, TEMP, DUMPS, join(HOME, 'AppData', 'Roaming')]) {
    mkdirSync(dir, { recursive: true });
  }
  copyFileSync(SOURCE, APP);
  writeFileSync(join(BOX, 'app', 'portable'), '');
  if (count === 0) return;
  mkdirSync(BIG);
  const content = Buffer.alloc(512, 7);
  for (let i = 0; i < count; i += 1) writeFileSync(join(BIG, `file-${i}.bin`), content);
  for (let i = 1; i <= 3; i += 1) {
    writeFileSync(join(DUMPS, `app-${i}.dmp`), Buffer.alloc(1024 * 1024, i));
  }
  ps(
    `$d=(Get-Date).AddDays(-20); foreach($root in ${quote(BIG)}, ${quote(DUMPS)}) { foreach($f in [IO.Directory]::EnumerateFiles($root)) { [IO.File]::SetCreationTime($f,$d); [IO.File]::SetLastWriteTime($f,$d) }; [IO.Directory]::SetCreationTime($root,$d); [IO.Directory]::SetLastWriteTime($root,$d) }`,
    600_000,
  );
}

async function launch(name) {
  const log = join(OUT, `launcher-${name}.log`);
  const handle = openSync(log, 'w');
  const env = { ...process.env, TEMP, TMP: TEMP, LOCALAPPDATA: LOCAL, USERPROFILE: HOME };
  env.APPDATA = join(HOME, 'AppData', 'Roaming');
  for (const variable of ['OneDrive', 'OneDriveConsumer', 'OneDriveCommercial'])
    delete env[variable];
  spawn(
    'pwsh',
    ['-NoProfile', '-File', join(import.meta.dirname, 'launch-hidden.ps1'), APP, String(PORT)],
    { stdio: ['ignore', handle, handle], windowsHide: true, env },
  ).unref();
  const until = Date.now() + 90_000;
  while (page === null && Date.now() < until) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      page =
        browser
          .contexts()[0]
          .pages()
          .find((p) => p.url().startsWith('http://tauri.localhost')) ?? null;
    } catch {
      // Not listening yet.
    }
    if (page === null) await sleep(500);
  }
  check(page !== null, `la app no abrió: ${readFileSync(log, 'utf8').trim().slice(-600)}`);
  page.on('console', (m) => m.type() === 'error' && consoleErrors.push(`${name}: ${m.text()}`));
  page.on('pageerror', (e) => consoleErrors.push(`${name}: ${e.message}`));
  page.setDefaultTimeout(20_000);
  await page.locator('.rail-disk').first().waitFor();
  if ((await page.locator('nav.rail').innerText()).includes('Summary')) {
    await go(5);
    await page.locator('select:has(option[value="es"])').selectOption('es');
    await page.getByRole('heading', { name: 'Ajustes', level: 1 }).waitFor();
  }
}

/** Starts close-window.ps1 on the hidden desktop; it waits for `go` before closing the window. */
async function startCloser(press) {
  rmSync(SIGNALS, { recursive: true, force: true });
  mkdirSync(SIGNALS, { recursive: true });
  const script = join(import.meta.dirname, 'close-window.ps1');
  const output = join(SIGNALS, 'result.json');
  const child = spawn(
    'pwsh',
    ['-NoProfile', '-File', join(import.meta.dirname, 'on-desktop.ps1'), script, output, '420'],
    {
      stdio: 'ignore',
      windowsHide: true,
      timeout: 450_000,
      env: { ...process.env, SW_APP: APP, SW_SIGNALS: SIGNALS, SW_PRESS: press },
    },
  );
  const done = new Promise((ok) => child.on('exit', ok));
  const read = async (file, seconds) => {
    const until = Date.now() + seconds * 1000;
    while (!existsSync(file)) {
      check(Date.now() < until, `el ayudante no escribió ${file} en ${seconds} s`);
      await sleep(100);
    }
    const value = JSON.parse(readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
    check(value.error === null, `ayudante: ${value.error}`);
    return value;
  };
  const until = Date.now() + 60_000;
  while (!existsSync(join(SIGNALS, 'ready'))) {
    check(Date.now() < until && child.exitCode === null, 'el ayudante no arrancó');
    await sleep(100);
  }
  return {
    close: () => writeFileSync(join(SIGNALS, 'go'), ''),
    seen: () => read(join(SIGNALS, 'seen.json'), 40),
    press: () => writeFileSync(join(SIGNALS, 'press'), ''),
    result: async () => {
      await done;
      return read(output, 5);
    },
  };
}

/** Scans, chooses the two rules of the test profile and leaves the confirmation on screen. */
async function choose() {
  await disk().first().click();
  await go(0);
  const welcome = page.getByRole('heading', { name: 'Bienvenido a Spacewise' });
  if (
    await welcome
      .waitFor({ timeout: 3000 })
      .then(() => true)
      .catch(() => false)
  )
    await button('Ahora no').click();
  await disk().first().click();
  await go(0);
  await button('Analizar ahora').click();
  await button('Elegir qué limpiar').waitFor({ timeout: SCAN_CAP });
  await go(2);
  await page.locator('.clean-row[data-rule="user-temp"]').waitFor();
  for (const box of await page.locator('.clean-row input[type=checkbox]').all())
    if (await box.isChecked()) await box.uncheck({ force: true });
  const wanted = ['user-temp', 'crashdumps'];
  for (const rule of wanted) {
    const row = page.locator(`.clean-row[data-rule="${rule}"]`);
    await row.getByRole('checkbox').first().check();
    await row.locator('.clean-open').click();
    const paths = await row.locator('.clean-paths li').allInnerTexts();
    check(paths.length > 0, `${rule}: la fila no enseña carpetas`);
    // Lock: nothing from outside the test profile may reach the plan.
    for (const path of paths) {
      check(path.toLowerCase().includes(HOME.toLowerCase()), `ruta ajena en la fila: ${path}`);
    }
  }
  await button('Continuar').click();
  const confirm = page.locator('.clean.confirm');
  await confirm.waitFor();
  const rules = await confirm
    .locator('.confirm-row')
    .evaluateAll((rows) => rows.map((r) => r.getAttribute('data-rule')));
  check([...rules].sort().join() === [...wanted].sort().join(), `plan inesperado: ${rules}`);
  return rules;
}

const filesIn = (dir) => (existsSync(dir) ? readdirSync(dir).length : 0);

/** Starts the cleanup, closes the window with the progress on screen and returns what appeared. */
async function closeWhileCleaning(press) {
  const closer = await startCloser(press);
  await page.locator('.clean.confirm .clean-foot .btn-primary').click({ noWaitAfter: true });
  await page.locator('.cleanup[data-step="running"]').waitFor({ timeout: 30_000 });
  const t0 = Date.now();
  closer.close();
  const seen = await closer.seen();
  check(
    seen.dialog !== null,
    `no apareció el diálogo (terminó el proceso: ${seen.exited}, a los ${seen.secondsToExit} s; quedaban ${filesIn(BIG)} ficheros; ventanas: ${seen.windows})`,
  );
  const { title, texts, buttons } = seen.dialog;
  check(seen.dialog.aliveWhileAsking && seen.dialog.stillOpen, 'el cierre no quedó retenido');
  check(
    buttons.includes(STAY) && buttons.includes(STOP),
    `botones inesperados: ${buttons.join(', ')}`,
  );
  check(texts.includes('Hay una limpieza en curso'), `textos inesperados: ${texts.join(' / ')}`);
  return {
    closer,
    t0,
    said: `diálogo a los ${seen.dialog.seconds} s, título «${title}», botones ${buttons.map((b) => `«${b}»`).join(' y ')}, texto «${texts.join(' / ')}»`,
  };
}

mkdirSync(OUT, { recursive: true });
try {
  await step('1. Sin limpieza: cerrar no pregunta', 180_000, async () => {
    prepare();
    await launch('idle');
    check(existsSync(DATA), 'no usa la carpeta portable');
    await sleep(3000);
    const closer = await startCloser('');
    closer.close();
    const result = await closer.result();
    check(!result.dialogSeenLater, `apareció un diálogo: ${JSON.stringify(result.dialog)}`);
    check(result.exited, `el proceso sigue vivo a los ${result.secondsToExit} s`);
    check(result.secondsToExit < 10, `tardó ${result.secondsToExit} s`);
    return `sin diálogo; el proceso terminó en ${result.secondsToExit} s`;
  });

  await step(`2. Limpiando ${FILES} ficheros: «${STAY}»`, 900_000, async () => {
    prepare(FILES);
    await launch('stay');
    const rules = await choose();
    const before = ownInBin();
    const { closer, t0, said } = await closeWhileCleaning(STAY);
    const atPress = await cleanupStep();
    closer.press();
    const result = await closer.result();
    check(result.dialog.gone, 'el diálogo sigue abierto tras pulsar');
    await page.locator('.cleanup[data-step="result"]').waitFor({ timeout: 600_000 });
    const lasted = (Date.now() - t0) / 1000;
    await page.screenshot({ path: join(OUT, 'stay-result.png') });
    const title = (await page.locator('main h1').first().innerText()).replace(/\s+/g, ' ');
    check(!title.includes('Paraste'), `la limpieza salió parada: ${title}`);
    check(!existsSync(BIG), `quedan ${filesIn(BIG)} ficheros sin limpiar`);
    check(filesIn(DUMPS) === 0, `quedan ${filesIn(DUMPS)} volcados sin limpiar`);
    check(atPress === 'running', `la limpieza había acabado antes de contestar (${atPress})`);
    return `${said}; orden ${rules.join(', ')}; la limpieza acabó ${lasted.toFixed(1)} s después del cierre («${title}»), app abierta; ${ownInBin() - before} elemento(s) a la Papelera`;
  });

  await step(`3. Limpiando ${FILES} ficheros: «${STOP}»`, 900_000, async () => {
    prepare(FILES);
    await launch('stop');
    const rules = await choose();
    const before = ownInBin();
    const { closer, said } = await closeWhileCleaning(STOP);
    const atPress = await cleanupStep();
    closer.press();
    const result = await closer.result();
    check(result.exited, `el proceso no terminó en ${result.secondsToExit} s`);
    const launcher = readFileSync(join(OUT, 'launcher-stop.log'), 'utf8').trim();
    const code = /exit code (0x[0-9A-F]+)/.exec(launcher)?.[1] ?? 'desconocido';
    const sent = ownInBin() - before;
    const left = { big: filesIn(BIG), dumps: filesIn(DUMPS) };
    check(atPress === 'running', `la limpieza había acabado antes de contestar (${atPress})`);
    check(code === '0x00000000', `código de salida ${code}`);
    check(left.dumps === 3, `quedan ${left.dumps} de 3 volcados: siguió con lo no empezado`);

    await browser.close().catch(() => {});
    browser = null;
    page = null;
    await sleep(2000);
    await launch('reopen');
    await disk().first().click();
    await go(4);
    await page.getByText('Archivos temporales del usuario').first().waitFor();
    const toggle = page.locator('main [data-run] [aria-expanded="false"]').first();
    if (await toggle.isVisible().catch(() => false)) await toggle.click();
    const history = await page.locator('main').innerText();
    await page.screenshot({ path: join(OUT, 'stop-history.png') });
    const lines = readFileSync(join(DATA, 'operations', 'operations.jsonl'), 'utf8')
      .trim()
      .split('\n')
      .map((line) => JSON.parse(line));
    const log = lines.map((l) => `${l.action}:${l.rule || '-'}:${l.result}:${l.detail ?? ''}`);
    check(
      lines.some((l) => l.action === 'note' && l.result === 'cancelled'),
      `el registro no la marca como parada: ${log.join(' | ')}`,
    );
    check(!/failed=[1-9]|error/i.test(log.join(' ')), `errores en el registro: ${log.join(' | ')}`);
    // The diagnostic log of the app, if it wrote one (the WebView2 profile is not ours).
    const logs = readdirSync(DATA, { recursive: true }).filter(
      (f) => f.endsWith('.log') && !f.startsWith('EBWebView'),
    );
    const errors = logs.flatMap((f) =>
      readFileSync(join(DATA, f), 'utf8')
        .split('\n')
        .filter((l) => /\b(ERROR|WARN)\b/.test(l)),
    );
    check(
      errors.length === 0,
      `avisos en el registro de la app: ${errors.slice(0, 3).join(' // ')}`,
    );
    return `${said}; orden ${rules.join(', ')}; salió solo en ${result.secondsToExit} s (código ${code}); en su sitio ${left.dumps}/3 volcados y ${left.big} ficheros de la carpeta grande; ${sent} elemento(s) a la Papelera; registro ${log.join(' | ')}; Historial: ${history.replace(/\s+/g, ' ').slice(0, 600)}`;
  });

  await step('Sin errores en la consola', 10_000, async () => {
    check(consoleErrors.length === 0, consoleErrors.slice(0, 3).join(' // '));
  });
} finally {
  await leave();
  const removed = ownInBin(true);
  const still = ownInBin();
  rmSync(BOX, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  await sleep(3000);
  const alive = leftovers();
  console.log(
    `Recogido: ${removed} elemento(s) de prueba fuera de la Papelera (quedan ${still}) y la caja borrada. Procesos vivos: ${alive || 'ninguno'}.`,
  );
  writeFileSync(
    join(OUT, 'report.json'),
    JSON.stringify({ report, files: FILES, removed, still, alive }, null, 2),
  );
}
process.exit(report.some((r) => r.result === 'FALLA') ? 1 : 0);

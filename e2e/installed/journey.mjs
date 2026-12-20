// Recorrido de la 0.4 sobre la app COMPILADA de verdad (no el simulador), sin tocar la instalada ni los
// datos de quien usa el equipo:
//   - copia el ejecutable a una carpeta de usar y tirar con el fichero `portable`: sus datos van ahí;
//   - la arranca con un perfil de prueba (TEMP, LOCALAPPDATA, APPDATA y USERPROFILE), así que las reglas
//     solo miran carpetas creadas por este guion;
//   - antes de limpiar comprueba que todo lo elegido está dentro de ese perfil, y al acabar quita de la
//     Papelera solo lo que él mismo mandó.
// Uso: node e2e/installed/journey.mjs [--app=<Spacewise.exe>] [--drive=D]
// Salida: target/installed-journey/report.json y capturas. En CI corre en el flujo `journey` (semanal y a mano).

import { execFileSync, spawn } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  openSync,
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
const OUT = join(ROOT, 'target', 'installed-journey');
const BOX = join(OUT, 'caja');
const APP = join(BOX, 'app', 'Spacewise.exe');
const HOME = join(BOX, 'perfil');
const LOCAL = join(HOME, 'AppData', 'Local');
const TEMP = join(LOCAL, 'Temp');
const PORT = 9334;
const SCAN_CAP = 6 * 60_000;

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

/** Cierra solo la copia de este guion, nunca otro Spacewise abierto. */
function stopCopy() {
  ps(
    `Get-CimInstance Win32_Process -Filter "Name='Spacewise.exe'" | Where-Object ExecutablePath -eq ${quote(APP)} | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }`,
  );
}

/** Lo de la Papelera que salió del perfil de prueba; con `remove`, lo quita (y solo eso). */
function ownInBin(remove = false) {
  const script = `
$n = 0
foreach ($i in @((New-Object -ComObject Shell.Application).Namespace(10).Items())) {
  $from = [string]$i.ExtendedProperty('System.Recycle.DeletedFrom')
  if ($from.StartsWith(${quote(TEMP)}, 'OrdinalIgnoreCase')) {
    $n++
    ${remove ? `$r = $i.Path; $m = Join-Path (Split-Path $r) ((Split-Path $r -Leaf) -replace '^\\$R', '$I'); if ((Split-Path $r -Leaf) -like '$R*') { Remove-Item -LiteralPath $r -Recurse -Force; Remove-Item -LiteralPath $m -Force -ErrorAction SilentlyContinue }` : ''}
  }
}
$n`;
  return Number(ps(script));
}

const report = [];
let browser = null;
let page = null;
let failed = false;
const consoleErrors = [];

async function step(name, cap, fn) {
  if (failed) {
    report.push({ name, result: 'OMITIDA' });
    console.log(`OMITIDA  ${name}`);
    return;
  }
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
    failed = true;
    entry.result = 'FALLA';
    entry.note = String(error.message ?? error).slice(0, 900);
    entry.visible = (
      await page
        ?.locator('body')
        .innerText()
        .catch(() => '')
    )?.slice(0, 1500);
    await page?.screenshot({ path: join(OUT, 'fallo.png') }).catch(() => {});
  } finally {
    clearTimeout(timer);
  }
  entry.seconds = Math.round((Date.now() - t0) / 100) / 10;
  report.push(entry);
  console.log(`${entry.result.padEnd(8)} ${name} (${entry.seconds} s) ${entry.note}`);
}

const shot = async (name) => {
  // La barra y el mapa entran animados: se retrata el final.
  await sleep(1200);
  await page.screenshot({ path: join(OUT, `${name}.png`) });
  await readable(name);
};
/** Lo que el Narrador recibe de WebView2: todo lo que toma el foco tiene papel y nombre. */
async function readable(name) {
  const cdp = await page.context().newCDPSession(page);
  const { nodes } = await cdp.send('Accessibility.getFullAXTree');
  await cdp.detach();
  const text = (v) => String(v?.value ?? '').trim();
  const focusable = nodes.filter(
    (n) =>
      !n.ignored &&
      n.properties?.some((q) => q.name === 'focusable' && q.value.value === true) &&
      !['RootWebArea', 'generic', 'main'].includes(text(n.role)),
  );
  const mute = focusable.filter((n) => text(n.name) === '');
  check(focusable.length > 0, `${name}: nada toma el foco`);
  check(mute.length === 0, `${name}: sin nombre: ${mute.map((n) => text(n.role)).join(', ')}`);
  spoken[name] = focusable.map((n) => `${text(n.role)}: ${text(n.name)}`);
}
const spoken = {};
const button = (name, exact = true) => page.getByRole('button', { name, exact });
const disk = () =>
  page.locator('nav.rail .rail-disk', { hasText: new RegExp(`\\(${DRIVE}:\\)|^${DRIVE}:`) });
// Posición en el riel de las vistas que recorre este guion: 1 Resumen, 2 Explorar, 3 Limpieza,
// 4 Historial y 5 Ajustes. Duplicados (0.5) va entre Limpieza e Historial.
const RAIL = { 1: 0, 2: 1, 3: 2, 4: 4, 5: 5 };
const go = async (index) => {
  // Por el riel: los atajos con Alt no llegan a WebView2 por el canal de depuración.
  await page.locator('nav.rail .rail-view').nth(RAIL[index]).click();
  await sleep(300);
};
const title = () => page.locator('main h1').first();
const still = () => page.waitForFunction(() => !document.querySelector('[data-moving]'));

function prepare() {
  check(
    existsSync(SOURCE),
    `no existe ${SOURCE}: compila antes con «pnpm tauri build --no-bundle»`,
  );
  rmSync(BOX, { recursive: true, force: true });
  for (const dir of [
    join(BOX, 'app'),
    join(TEMP, 'prueba-vieja'),
    join(HOME, 'AppData', 'Roaming'),
  ]) {
    mkdirSync(dir, { recursive: true });
  }
  copyFileSync(SOURCE, APP);
  writeFileSync(join(BOX, 'app', 'portable'), '');
  for (let i = 1; i <= 3; i += 1) {
    writeFileSync(join(TEMP, 'prueba-vieja', `viejo-${i}.bin`), Buffer.alloc(8 * 1024 * 1024, i));
  }
  // Al lado, algo que ninguna regla ofrece: tiene que seguir ahí al final.
  writeFileSync(join(HOME, 'ajeno.bin'), Buffer.alloc(1024 * 1024, 9));
  ps(
    `$d=(Get-Date).AddDays(-20); Get-ChildItem -LiteralPath ${quote(join(TEMP, 'prueba-vieja'))} | ForEach-Object { $_.CreationTime=$d; $_.LastAccessTime=$d; $_.LastWriteTime=$d }; $f=Get-Item -LiteralPath ${quote(join(TEMP, 'prueba-vieja'))}; $f.CreationTime=$d; $f.LastWriteTime=$d`,
  );
}

async function launch() {
  const launcherLog = openSync(join(OUT, 'launcher.log'), 'w');
  const env = { ...process.env, TEMP, TMP: TEMP, LOCALAPPDATA: LOCAL, USERPROFILE: HOME };
  env.APPDATA = join(HOME, 'AppData', 'Roaming');
  for (const name of ['OneDrive', 'OneDriveConsumer', 'OneDriveCommercial']) delete env[name];
  spawn(
    'pwsh',
    ['-NoProfile', '-File', join(import.meta.dirname, 'launch-hidden.ps1'), APP, String(PORT)],
    { stdio: ['ignore', launcherLog, launcherLog], windowsHide: true, env },
  ).unref();
  const until = Date.now() + 90_000;
  let seen = '';
  while (page === null && Date.now() < until) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      page =
        browser
          .contexts()[0]
          .pages()
          .find((p) => p.url().startsWith('http://tauri.localhost')) ?? null;
      seen =
        browser
          .contexts()
          .flatMap((c) => c.pages().map((p) => p.url()))
          .join(', ') || 'sin páginas';
    } catch (error) {
      // Todavía no escucha.
      seen = String(error.message).split('\n')[0].slice(0, 160);
    }
    if (page === null) await sleep(500);
  }
  if (page === null) {
    // What the launcher said and whether the app is alive: the difference between a slow start and
    // an app that never ran.
    const said = readFileSync(join(OUT, 'launcher.log'), 'utf8').trim().slice(-600);
    const alive = ps(
      `@(Get-CimInstance Win32_Process | Where-Object ExecutablePath -eq ${quote(APP)}).Count`,
    ).trim();
    check(
      false,
      `la app no abrió (procesos vivos: ${alive}; lanzador: ${said || 'sin salida'}; último intento: ${seen})`,
    );
  }
  page.on('console', (m) => m.type() === 'error' && consoleErrors.push(m.text()));
  page.on('pageerror', (e) => consoleErrors.push(e.message));
  page.setDefaultTimeout(20_000);
  await page.locator('.rail-disk').first().waitFor();
  if ((await page.locator('nav.rail').innerText()).includes('Summary')) {
    await go(5);
    await page.locator('select:has(option[value="es"])').selectOption('es');
    await page.getByRole('heading', { name: 'Ajustes', level: 1 }).waitFor();
  }
}

/** Fotogramas desde el doble clic en la pieza con más dentro, hasta después de la transición. */
/** Position of the biggest piece that can be entered: the biggest of all may be a file. */
async function firstFolder() {
  const at = await page.evaluate(() =>
    [...document.querySelectorAll('.explorer-block')].findIndex((b) => b.dataset.enter === 'true'),
  );
  check(at >= 0, 'el mapa no tiene ninguna carpeta en la que entrar');
  return at;
}

async function enterAndMeasure(index = 0) {
  await still();
  return page.evaluate(
    (at) =>
      new Promise((done) => {
        const count = () => document.querySelectorAll('[data-piece]').length;
        const before = count();
        const times = [];
        const moving = [];
        const start = performance.now();
        let most = 0;
        const tick = (now) => {
          times.push(now - start);
          moving.push(document.querySelector('[data-moving]') !== null);
          most = Math.max(most, count());
          if (now - start < 900) requestAnimationFrame(tick);
          else {
            const gaps = times.slice(1).map((t, i) => ({
              at: times[i],
              ms: t - times[i],
              // Entre dos fotogramas de la animación: es lo que se ve como un tirón.
              moving: moving[i] && moving[i + 1],
            }));
            const sorted = gaps.map((g) => g.ms).sort((a, b) => a - b);
            done({
              before,
              most,
              after: count(),
              median: sorted[Math.floor(sorted.length / 2)],
              jerk: Math.max(0, ...gaps.filter((g) => g.moving).map((g) => g.ms)),
              slow: gaps.filter((g) => g.ms > 34).map((g) => [Math.round(g.at), Math.round(g.ms)]),
            });
          }
        };
        requestAnimationFrame(tick);
        document
          .querySelectorAll('.explorer-block')
          .item(at)
          .dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
      }),
    index,
  );
}

mkdirSync(OUT, { recursive: true });
try {
  await step('Preparar el perfil de prueba', 60_000, async () => prepare());
  await step('Abrir la app en su propia carpeta', 120_000, async () => {
    await launch();
    check(existsSync(join(BOX, 'app', 'data')), 'no usa la carpeta portable');
    await shot('1-inicio');
  });
  await step('Analizar y cancelar a mitad', 60_000, async () => {
    await go(1);
    // A data folder never used: the welcome is shown once, and closing it is remembered.
    await page.getByRole('heading', { name: 'Bienvenido a Spacewise' }).waitFor();
    await shot('0-bienvenida');
    await button('Ahora no').click();
    await disk().first().click();
    await go(1);
    await button('Analizar ahora').click();
    await page.getByRole('progressbar').first().waitFor();
    const t0 = Date.now();
    await button('Cancelar análisis').click();
    await page.getByRole('progressbar').first().waitFor({ state: 'hidden' });
    return `se paró en ${Date.now() - t0} ms`;
  });
  await step('Analizar entero', SCAN_CAP + 20_000, async () => {
    const t0 = Date.now();
    await button('Analizar ahora').click();
    await button('Elegir qué limpiar').waitFor({ timeout: SCAN_CAP });
    await shot('2-resumen');
    return `${DRIVE}: en ${Math.round((Date.now() - t0) / 1000)} s`;
  });
  await step('Explorar: elegir, entrar, subir y fluidez', 90_000, async () => {
    const notes = [];
    let jerk = 0;
    for (const mode of ['Mosaico', 'Anillos']) {
      await go(2);
      await button(mode).click();
      const block = page.locator('.explorer-block').first();
      await block.waitFor({ state: 'attached' });
      await still();
      const crumbs = page.locator('.explorer-crumbs button:not(.explorer-up)');
      const before = await crumbs.count();
      const name = page.locator('.explorer-detail-name');
      const folder = await name.innerText();
      await block.focus();
      await page.keyboard.press('Space');
      check((await name.innerText()) !== folder, `${mode}: Espacio no elige`);
      check((await crumbs.count()) === before, `${mode}: elegir ha entrado`);
      for (let turn = 1; turn <= 3; turn += 1) {
        const profiling = turn === 1 && process.argv.includes('--profile');
        const cdp = profiling ? await page.context().newCDPSession(page) : null;
        if (cdp !== null) {
          await cdp.send('Profiler.enable');
          await cdp.send('Profiler.setSamplingInterval', { interval: 200 });
          await cdp.send('Profiler.start');
        }
        const f = await enterAndMeasure(await firstFolder());
        if (cdp !== null) {
          const { profile } = await cdp.send('Profiler.stop');
          await cdp.detach();
          writeFileSync(join(OUT, `profile-${mode}.json`), JSON.stringify(profile));
        }
        check((await crumbs.count()) === before + 1, `${mode}: el doble clic no entra`);
        jerk = Math.max(jerk, f.jerk);
        if (turn === 1) await shot(`3-${mode.toLowerCase()}`);
        notes.push(
          `${mode} ${turn}: ${f.before}→${f.after} piezas (tope ${f.most}), mediana ${f.median.toFixed(1)} ms, lentos [momento, ms] ${JSON.stringify(f.slow)}`,
        );
        await still();
        if (mode === 'Anillos') await page.locator('.explorer-center').click();
        else await button('Subir un nivel').click();
        await page.waitForFunction(
          (n) =>
            document.querySelectorAll('.explorer-crumbs button:not(.explorer-up)').length === n,
          before,
        );
        await still();
      }
      // REQ-016 se mide con muchas piezas: se entra en varias carpetas y cuenta la que más mueve.
      let most = null;
      const blocks = Math.min(12, await page.locator('.explorer-block').count());
      for (let at = 0; at < blocks; at += 1) {
        const f = await enterAndMeasure(at);
        if ((await crumbs.count()) === before) continue;
        jerk = Math.max(jerk, f.jerk);
        if (most === null || f.most > most.most) most = f;
        await still();
        // La pieza puede estar varios niveles más abajo: se vuelve por las migas.
        await crumbs.nth(before - 1).click();
        await page.waitForFunction(
          (n) =>
            document.querySelectorAll('.explorer-crumbs button:not(.explorer-up)').length === n,
          before,
        );
        await still();
      }
      if (most !== null)
        notes.push(
          `${mode}, la de más piezas: ${most.before}→${most.after} (tope ${most.most}), mediana ${most.median.toFixed(1)} ms, lentos ${JSON.stringify(most.slow)}`,
        );
    }
    // A timing figure depends on the machine and on the hidden desktop: it only fails the journey
    // with --strict-motion. Without it the pause is reported and the journey goes on.
    if (process.argv.includes('--strict-motion'))
      check(jerk < 50, `la animación se para ${jerk.toFixed(0)} ms (REQ-016)`);
    else if (jerk >= 50) notes.push(`AVISO: la animación se para ${jerk.toFixed(0)} ms`);
    notes.unshift(`fotograma más largo con las piezas en marcha: ${jerk.toFixed(0)} ms`);
    return notes.join(' · ');
  });
  await step('Limpieza: elegir solo lo del perfil de prueba', 60_000, async () => {
    await go(3);
    const row = page.locator('.clean-row[data-rule="user-temp"]');
    await row.waitFor();
    const boxes = page.locator('.clean-row input[type=checkbox]');
    for (const box of await boxes.all())
      if (await box.isChecked()) await box.uncheck({ force: true });
    await row.getByRole('checkbox').first().check();
    await row.locator('.clean-open').click();
    const paths = await row.locator('.clean-paths li').allInnerTexts();
    check(paths.length > 0, 'la fila no enseña carpetas');
    // Candado: sin esto no se sigue. Nada de fuera del perfil de prueba puede llegar al plan.
    for (const path of paths) {
      check(path.toLowerCase().includes(HOME.toLowerCase()), `ruta ajena en la fila: ${path}`);
    }
    await button('Continuar').click();
    const confirm = page.locator('.clean.confirm');
    await confirm.waitFor();
    check(
      await confirm.locator('h1').evaluate((h) => h === document.activeElement),
      'el foco no entra en el título',
    );
    const rules = await confirm
      .locator('.confirm-row')
      .evaluateAll((rows) => rows.map((r) => r.getAttribute('data-rule')));
    check(rules.length === 1 && rules[0] === 'user-temp', `plan inesperado: ${rules}`);
    await shot('4-confirmar');
    await confirm.getByRole('button', { name: /^Ver archivos/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByText('viejo-1.bin').waitFor();
    const files = await dialog.locator('.clean-files').innerText();
    check(!files.includes('ajeno.bin'), 'la lista incluye algo de fuera de la regla');
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    return `${paths.length} carpeta(s), todas del perfil de prueba`;
  });
  await step('Limpieza real de los archivos de prueba', 120_000, async () => {
    const before = ownInBin();
    await page.locator('.clean.confirm .clean-foot .btn-primary').click();
    await page.locator('.cleanup[data-step="result"]').waitFor({ timeout: 90_000 });
    await shot('5-resultado');
    for (const i of [1, 2, 3]) {
      check(
        !existsSync(join(TEMP, 'prueba-vieja', `viejo-${i}.bin`)),
        `viejo-${i}.bin sigue en su sitio`,
      );
    }
    check(existsSync(join(HOME, 'ajeno.bin')), 'se llevó algo que no estaba en el plan');
    const after = ownInBin();
    check(after > before, 'lo limpiado no está en la Papelera');
    const heading = (await title().innerText()).replace(/\s+/g, ' ');
    const said = await page.locator('.cleanup[data-step="result"]').innerText();
    check(
      !/No se limpió nada|No se ha borrado nada/.test(said),
      `dice que no se limpió nada: ${heading}`,
    );
    check(await button('Vaciar la Papelera…').isVisible(), 'no ofrece vaciar la Papelera');
    return heading;
  });
  await step('Historial enseña esa limpieza', 30_000, async () => {
    await go(4);
    await page.getByText('Archivos temporales del usuario').first().waitFor();
    await shot('6-historial');
  });
  await step('Ajustes y Programar en portable', 30_000, async () => {
    await go(5);
    for (const group of ['Qué se limpia', 'Avanzado', 'General']) await button(group).click();
    await shot('7-ajustes');
    // Los patrones tienen que salir iguales en el mapa, la barra y la leyenda.
    const patterns = page.getByRole('checkbox', { name: /Patrones además del color/ });
    await patterns.click();
    await go(2);
    await page.waitForTimeout(800);
    await shot('8-patrones-explorar');
    await go(1);
    await page.waitForTimeout(800);
    await shot('9-patrones-resumen');
    await go(5);
    await button('General').click();
    await patterns.click();
    await go(3);
    // The result of the cleanup is still on screen, and it offers one way out or another: what
    // went to the Recycle Bin can stay there, and a partial cleanup goes back to the list.
    for (const name of ['Dejarlo ahí por ahora', 'Volver a Limpieza']) {
      const out = button(name);
      if (await out.isVisible().catch(() => false)) await out.click();
    }
    await button('Programar…').click();
    // Solo se abre: este guion no crea tareas en Windows.
    await page.locator('.sched h1').waitFor();
  });
  await step('Nube: pantalla y mapa', 90_000, async () => {
    const cloud = page.locator('nav.rail .rail-item', { hasText: 'No es un disco' });
    if ((await cloud.count()) === 0) return 'no hay unidad de nube en este equipo';
    await cloud.first().click();
    await button('Ver el mapa').click();
    await page.locator('.explorer-block').first().waitFor({ state: 'attached', timeout: 60_000 });
    check((await button('Añadir a la limpieza').count()) === 0, 'el mapa de la nube deja limpiar');
    return 'mapa de solo lectura';
  });
  await step('Sin errores en la consola', 5_000, async () => {
    check(consoleErrors.length === 0, consoleErrors.slice(0, 3).join(' // '));
  });
} finally {
  await browser?.close().catch(() => {});
  stopCopy();
  await sleep(1500);
  const left = ownInBin(true);
  rmSync(BOX, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  console.log(`Recogido: ${left} elemento(s) de prueba fuera de la Papelera y la caja borrada.`);
  writeFileSync(join(OUT, 'report.json'), JSON.stringify({ report, spoken }, null, 2));
}
process.exit(failed ? 1 : 0);

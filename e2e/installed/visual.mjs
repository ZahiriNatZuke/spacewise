// Visual comparison capture for Spacewise. Walks every screen in light and dark and saves PNGs.
//   Installed app (REAL window captures via CopyFromScreen):  node e2e/installed/visual.mjs
//   Mock simulator (Playwright screenshots, 1280x800):        node e2e/installed/visual.mjs --sim=http://localhost:5199
//   Validate without launching anything:                      node e2e/installed/visual.mjs --dry
// Output: test-results/visual/<mode>-<NN>-<screen>-<light|dark>.png and report.json.
// Hard cap of 2 min per screen and at most one retry; no unbounded waits.
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { chromium } from '@playwright/test';

const ROOT = join(import.meta.dirname, '..', '..');
const OUT = join(ROOT, 'test-results', 'visual');
const APP = join(process.env.LOCALAPPDATA ?? '', 'Programs', 'Spacewise', 'Spacewise.exe');
const PORT = 9333;
const DISK = 'D';
const arg = (n) => process.argv.find((a) => a.startsWith(`--${n}`));
const DRY = arg('dry') !== undefined;
const SIM = arg('sim=')?.slice(6) ?? null;
const MODE = SIM ? 'sim' : 'real';
const SCREEN_CAP = 120_000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log(new Date().toTimeString().slice(0, 8), ...a);

const SCREENS = [
  'resumen-sin-analizar',
  'escaneo-en-vivo',
  'resumen-analizado',
  'explorar-mosaico',
  'explorar-anillos',
  'limpieza',
  'revisar-limpieza',
  'historial',
  'ajustes',
];

if (DRY) {
  const checks = [
    ['playwright chromium', typeof chromium.connectOverCDP === 'function'],
    ['installed app present', existsSync(APP)],
  ];
  for (const [n, ok] of checks) console.log(`${ok ? 'OK ' : 'MISSING'} ${n}`);
  console.log(`screens (${SCREENS.length}) x 2 themes = ${SCREENS.length * 2} captures -> ${OUT}`);
  console.log(`mode would be: ${MODE}; cap per screen ${SCREEN_CAP / 1000}s, one retry max`);
  process.exit(checks[0][1] ? 0 : 1);
}

mkdirSync(OUT, { recursive: true });
let browser = null;
let page = null;
let appProc = null;
let simCtx = null;
const report = { mode: MODE, started: new Date().toISOString(), shots: [] };

function ps(script, timeout = 30_000) {
  return execFileSync('powershell.exe', ['-NoProfile', '-Command', script], {
    encoding: 'utf8',
    timeout,
  }).trim();
}

function appRunning() {
  return ps('(Get-Process Spacewise -ErrorAction SilentlyContinue | Measure-Object).Count') !== '0';
}

// Real screenshot of the window rectangle (what the user sees, with title bar and shadows excluded by GetWindowRect).
const CAPTURE_PS = `
param($out)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W { [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 public struct RECT { public int L,T,R,B; } }
'@
$p=Get-Process Spacewise -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if(-not $p){ throw 'no window' }
[W]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 250
$r=New-Object W+RECT
[W]::GetWindowRect($p.MainWindowHandle,[ref]$r) | Out-Null
$w=$r.R-$r.L; $h=$r.B-$r.T
$bmp=New-Object Drawing.Bitmap $w,$h
$g=[Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L,$r.T,0,0,$bmp.Size)
$bmp.Save($out); $g.Dispose(); $bmp.Dispose(); "$w x $h"
`;
const CAPTURE_FILE = join(OUT, '_capture.ps1');

async function snap(name) {
  const f = join(OUT, `${MODE}-${name}.png`);
  if (SIM) await page.screenshot({ path: f });
  else {
    writeFileSync(CAPTURE_FILE, CAPTURE_PS);
    execFileSync('powershell.exe', ['-NoProfile', '-File', CAPTURE_FILE, f], { timeout: 20_000 });
  }
  return f;
}

let lastSnapName = null;
async function snapNow() {
  return snap(lastSnapName);
}

async function connect() {
  if (SIM) {
    browser = await chromium.launch({ headless: true });
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'es' });
    await ctx.addInitScript(() => localStorage.setItem('spacewise.language', 'es'));
    simCtx = ctx;
    page = await ctx.newPage();
    await page.goto(`${SIM}/`, { waitUntil: 'domcontentloaded', timeout: 90_000 });
  } else {
    if (appRunning())
      throw new Error(
        'Spacewise is already running (another process may be using it); close it first',
      );
    spawn('powershell.exe', [
      '-NoProfile',
      '-Command',
      `$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=${PORT}'; Start-Process '${APP}'`,
    ]);
    const until = Date.now() + 30_000;
    while (Date.now() < until && page === null) {
      try {
        browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
        page =
          browser
            .contexts()[0]
            .pages()
            .find((p) => p.url().startsWith('http://tauri.localhost')) ?? null;
      } catch {
        /* not up yet */
      }
      if (page === null) await sleep(500);
    }
    if (page === null) throw new Error('could not attach to the app over CDP');
    appProc = true;
  }
  // Follow the app theme setting, not an emulated one; the theme is forced from Settings below.
  await page.emulateMedia({ colorScheme: null, reducedMotion: 'no-preference' }).catch(() => {});
  await page.locator('nav.rail').waitFor({ timeout: 30_000 });
}

const rail = () => page.locator('nav.rail');
const navItem = (label) =>
  rail()
    .locator('.rail-view, .rail-item')
    .filter({ hasText: new RegExp(`^\\s*${label}\\s*$`) })
    .first();
const diskItem = () =>
  rail()
    .locator('.rail-disk, .rail-item')
    .filter({ hasText: new RegExp(`\\(${DISK}:\\)|^${DISK}:`) })
    .first();

async function closeDialogs() {
  for (let i = 0; i < 3; i++) {
    if (
      !(await page
        .locator('dialog[open], [role=dialog]')
        .first()
        .isVisible()
        .catch(() => false))
    )
      return;
    await page.keyboard.press('Escape');
    await sleep(300);
  }
}
async function go(label) {
  await closeDialogs();
  await navItem(label).click({ timeout: 10_000 });
  await sleep(600);
}

async function forceLangAndTheme(theme) {
  await go('Ajustes').catch(async () => {
    await go('Settings');
  });
  const es = page.getByRole('button', { name: 'Español', exact: true });
  if (await es.isVisible().catch(() => false)) await es.click();
  await sleep(300);
  await page
    .getByRole('button', { name: theme === 'dark' ? 'Oscuro' : 'Claro', exact: true })
    .click();
  await sleep(700);
}

async function ensureScanned() {
  await go('Resumen');
  await diskItem().click();
  await sleep(500);
  const scanBtn = page
    .getByRole('button', { name: /Escanear este disco|Volver a analizar/ })
    .first();
  if (
    await page
      .getByRole('button', { name: /Revisar limpieza/ })
      .first()
      .isVisible()
      .catch(() => false)
  )
    return;
  await scanBtn.click();
  if (SIM) await page.evaluate(() => window.__mockProgress?.({ done: true })).catch(() => {});
  await page
    .getByRole('button', { name: /Revisar limpieza/ })
    .first()
    .waitFor({ timeout: 100_000 });
  await sleep(800);
}

const steps = {
  'resumen-sin-analizar': async () => {
    await go('Resumen');
    await diskItem().click();
    await sleep(700);
  },
  'escaneo-en-vivo': async () => {
    if (SIM) {
      // The simulator finishes scans by itself; a second page with ?holdscan=1 keeps one running.
      const main = page;
      page = await simCtx.newPage();
      try {
        await page.goto(`${SIM}/?holdscan=1`, { waitUntil: 'domcontentloaded', timeout: 90_000 });
        await page.locator('nav.rail').waitFor({ timeout: 30_000 });
        await diskItem().click();
        await sleep(400);
        await page
          .getByRole('button', { name: /Escanear este disco/ })
          .first()
          .click();
        await page.getByRole('button', { name: 'Cancelar análisis' }).waitFor({ timeout: 20_000 });
        await page.evaluate(() => {
          const g = 1024 ** 3;
          window.__mockProgress?.({
            allocated_bytes: 275 * g,
            entries: 612905,
            directories: 40000,
            elapsed_ms: 41_000,
            categories: [212 * g, 41 * g, 0, 0, 6 * g, 9 * g, 7 * g, 0],
            top: [
              { name: 'Juegos', allocated_bytes: 212 * g, category: 'games' },
              { name: 'Fotos', allocated_bytes: 71 * g, category: 'personal' },
            ],
          });
        });
        await sleep(600);
        await snapNow();
      } finally {
        await page.close();
        page = main;
      }
      return;
    }
    await go('Resumen');
    await diskItem().click();
    await sleep(400);
    const b = page.getByRole('button', { name: /Escanear este disco|Volver a analizar/ }).first();
    await b.click();
    await page.getByRole('button', { name: 'Cancelar análisis' }).waitFor({ timeout: 20_000 });
    await sleep(SIM ? 500 : 3000);
  },
  'resumen-analizado': async () => {
    if (
      await page
        .getByRole('button', { name: 'Cancelar análisis' })
        .isVisible()
        .catch(() => false)
    ) {
      if (SIM) await page.evaluate(() => window.__mockProgress?.({ done: true })).catch(() => {});
    }
    await ensureScanned();
  },
  'explorar-mosaico': async () => {
    await ensureScanned();
    await go('Explorar');
    await page
      .getByRole('button', { name: 'Mosaico' })
      .click()
      .catch(() => {});
    await sleep(800);
  },
  'explorar-anillos': async () => {
    await go('Explorar');
    await page.getByRole('button', { name: 'Anillos' }).click();
    await sleep(800);
  },
  limpieza: async () => {
    await go('Limpieza');
    await sleep(800);
  },
  'revisar-limpieza': async () => {
    await go('Resumen');
    await page
      .getByRole('button', { name: /Revisar limpieza/ })
      .first()
      .click();
    await page.getByRole('button', { name: 'Volver al resumen' }).waitFor({ timeout: 20_000 });
    await sleep(600);
  },
  historial: async () => {
    await go('Historial');
    await sleep(600);
  },
  ajustes: async () => {
    await go('Ajustes');
    await sleep(500);
  },
};

async function withCap(ms, fn) {
  let t;
  const cap = new Promise((_, rej) => {
    t = setTimeout(() => rej(new Error(`cap ${ms / 1000}s exceeded`)), ms);
  });
  try {
    return await Promise.race([fn(), cap]);
  } finally {
    clearTimeout(t);
  }
}

async function main() {
  await connect();
  let n = 0;
  for (const theme of ['light', 'dark']) {
    await forceLangAndTheme(theme);
    for (const s of SCREENS) {
      n += 1;
      const name = `${String(n).padStart(2, '0')}-${s}-${theme === 'light' ? 'claro' : 'oscuro'}`;
      const entry = { name, ok: false };
      for (let attempt = 0; attempt < 2 && !entry.ok; attempt++) {
        try {
          await withCap(SCREEN_CAP, async () => {
            lastSnapName = name;
            await steps[s]();
            entry.file =
              SIM && s === 'escaneo-en-vivo' ? join(OUT, `${MODE}-${name}.png`) : await snap(name);
          });
          entry.ok = true;
        } catch (e) {
          entry.error = String(e.message ?? e).slice(0, 300);
          log(`FAIL ${name} attempt ${attempt + 1}: ${entry.error}`);
          await closeDialogs().catch(() => {});
        }
      }
      report.shots.push(entry);
      writeFileSync(join(OUT, `report-${MODE}.json`), JSON.stringify(report, null, 2));
      log(entry.ok ? 'ok  ' : 'FAIL', name);
    }
  }
}

try {
  await main();
} finally {
  await browser?.close().catch(() => {});
  if (appProc) {
    try {
      ps('Get-Process Spacewise -ErrorAction SilentlyContinue | Stop-Process -Force');
    } catch {
      /* ignore */
    }
  }
}
const failed = report.shots.filter((s) => !s.ok).length;
console.log(`done: ${report.shots.length - failed}/${report.shots.length} captured; ${OUT}`);
process.exit(failed > 0 ? 1 : 0);

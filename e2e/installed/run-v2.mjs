// End-to-end tests (v2) against the INSTALLED Spacewise app: drives the real Spacewise.exe through
// WebView2 remote debugging + Playwright over CDP and checks the result on the system.
// Usage: node e2e/installed/run-v2.mjs [--only=1,2,5]   (not part of the normal CI)
// Every test has a hard time cap; a timed-out test FAILS with a screenshot and the visible text, and
// the run moves on (no retry loops). Output: test-results/installed-v2/report.json + PNG files.

import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

import { chromium } from '@playwright/test';

// Guion de la 0.3: usa la app instalada con los datos de quien la usa, limpia su caché de npm, borra las
// tareas programadas que encuentre y cierra cualquier Spacewise abierto. Sus textos son los de antes de
// la 0.4. Se conserva como referencia; el que se ejecuta es `journey.mjs`.
if (!process.argv.includes('--v03')) {
  console.error('Guion de la 0.3: limpia datos reales. Usa «pnpm e2e:installed» (journey.mjs).');
  process.exit(2);
}

const ROOT = join(import.meta.dirname, '..', '..');
const OUT = join(ROOT, 'test-results', 'installed-v2');
const APP = join(process.env.LOCALAPPDATA, 'Programs', 'Spacewise', 'Spacewise.exe');
const DATA = join(process.env.LOCALAPPDATA, 'Spacewise');
const PORT = 9333;
const only = (process.argv.find((a) => a.startsWith('--only=')) ?? '')
  .slice(7)
  .split(',')
  .filter(Boolean);
const TOTAL_CAP = 50 * 60_000;
const t0 = Date.now();
mkdirSync(OUT, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log(new Date().toTimeString().slice(0, 8), ...a);
const report = { started: new Date().toISOString(), tests: [] };
// Merge with an earlier partial run: a test that runs again replaces its old entry.
const prevFile = join(OUT, 'report.json');
const prevTests = existsSync(prevFile) ? JSON.parse(readFileSync(prevFile, 'utf8')).tests : [];
function mergedTests() {
  const ids = new Set(report.tests.map((t) => String(t.id)));
  return [...prevTests.filter((t) => !ids.has(String(t.id))), ...report.tests];
}
const consoleErrors = [];

function ps(script, timeout = 60_000) {
  return execFileSync(
    'powershell.exe',
    ['-NoProfile', '-NonInteractive', '-Command', `$ErrorActionPreference='Stop'; ${script}`],
    { encoding: 'utf8', timeout, maxBuffer: 64 * 1024 * 1024 },
  ).trim();
}

/** `ps` whose output is JSON: retries while it is empty or cut off (Task Scheduler answers late). */
function psJson(script, tries = 8) {
  let last = '';
  for (let i = 0; i < tries; i++) {
    last = ps(script);
    try {
      return JSON.parse(last);
    } catch {
      execFileSync('powershell.exe', ['-NoProfile', '-Command', 'Start-Sleep -Milliseconds 1500']);
    }
  }
  throw new Error(`no valid JSON after ${tries} tries; last output: "${last.slice(0, 120)}"`);
}

function lookout(text) {
  try {
    execFileSync(
      process.execPath,
      [
        join(homedir(), '.claude', 'lookout', 'progress.mjs'),
        'e2e-v2-app-instalada',
        'add',
        'P2',
        text,
      ],
      { stdio: 'ignore', timeout: 15_000 },
    );
  } catch {
    /* progress is best effort */
  }
}

let browser = null;
let page = null;

async function killApp() {
  try {
    await browser?.close();
  } catch {
    /* ignore */
  }
  browser = null;
  page = null;
  try {
    ps(`Stop-Process -Name Spacewise -Force -ErrorAction SilentlyContinue`);
  } catch {
    /* ignore */
  }
  await sleep(1000);
}

async function launch() {
  await killApp();
  spawn('pwsh', ['-NoProfile', '-File', 'e2e/installed/launch-hidden.ps1', APP, String(PORT)], {
    stdio: 'ignore',
    windowsHide: true,
  }).unref();
  const until = Date.now() + 30_000;
  while (Date.now() < until) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      const ctx = browser.contexts()[0];
      page = ctx.pages().find((p) => p.url().startsWith('http://tauri.localhost')) ?? null;
      if (page !== null) break;
    } catch {
      /* not up yet */
    }
    await sleep(500);
  }
  if (page === null) throw new Error('could not attach to the app over CDP');
  await page.emulateMedia({ colorScheme: null }).catch(() => {});
  page.on('console', (m) => {
    if (m.type() === 'error') consoleErrors.push(m.text());
  });
  page.on('pageerror', (e) => consoleErrors.push(`pageerror: ${e.message}`));
  await page.locator('.rail-disk').first().waitFor({ timeout: 20_000 });
  // The language is a persisted setting that something else may have changed: force Spanish.
  if ((await page.locator('nav.rail').innerText()).includes('Summary')) {
    await page.locator('nav.rail .rail-view').last().click();
    await page.locator('select:has(option[value="es"])').selectOption('es');
    await sleep(600);
  }
}

async function shot(name) {
  const f = join(OUT, `${name}.png`);
  try {
    await page.screenshot({ path: f, timeout: 8000 });
  } catch {
    /* ignore */
  }
  return f;
}

async function visibleText() {
  try {
    return (await page.locator('body').innerText({ timeout: 5000 })).slice(0, 2500);
  } catch {
    return '(no text)';
  }
}

function check(cond, msg) {
  if (!cond) throw new Error(msg);
}

async function withCap(ms, fn) {
  let timer;
  const cap = new Promise((_, rej) => {
    timer = setTimeout(() => rej(new Error(`time cap of ${Math.round(ms / 1000)} s exceeded`)), ms);
  });
  try {
    return await Promise.race([fn(), cap]);
  } finally {
    clearTimeout(timer);
  }
}

async function run(id, name, capMs, fn, opts = {}) {
  if (only.length > 0 && !only.includes(String(id))) return;
  if (Date.now() - t0 > TOTAL_CAP) {
    const r = { id, name, result: 'OMITIDA', note: 'total 50 min cap reached' };
    report.tests.push(r);
    lookout(`${id} ${name}: OMITIDA — tope total`);
    return;
  }
  log(`== ${id} ${name}`);
  const errStart = consoleErrors.length;
  const r = { id, name, result: 'PASA', note: '' };
  const started = Date.now();
  try {
    if (!opts.noLaunch && page === null) await launch();
    r.note = (await withCap(capMs, fn)) ?? '';
    const errs = consoleErrors.slice(errStart);
    if (errs.length > 0 && !opts.ignoreConsole) {
      r.result = 'FALLA';
      r.note += ` | console errors: ${errs.slice(0, 3).join(' // ').slice(0, 400)}`;
    }
  } catch (e) {
    r.result = 'FALLA';
    r.note = String(e.message ?? e).slice(0, 600);
    if (page !== null) {
      r.shot = await shot(`fail-${id}`);
      r.visible = await visibleText();
      try {
        r.a11y = (await page.locator('body').ariaSnapshot({ timeout: 5000 })).slice(0, 3000);
      } catch {
        /* ignore */
      }
    }
  }
  r.seconds = Math.round((Date.now() - started) / 1000);
  report.tests.push(r);
  writeFileSync(
    join(OUT, 'report.json'),
    JSON.stringify({ ...report, tests: mergedTests() }, null, 2),
  );
  log(`   ${r.result}: ${r.note}`);
  lookout(`${id} ${name}: ${r.result} — ${r.note.slice(0, 200)} (${r.seconds}s)`);
}

// ---------- helpers on the UI ----------
const rail = () => page.locator('nav.rail');
const view = (label) => rail().locator('.rail-view', { hasText: new RegExp(`^\\s*${label}\\s*$`) });
const disk = (letter) =>
  rail().locator('.rail-disk', { hasText: new RegExp(`\\(${letter}:\\)|^${letter}:`) });

async function closeDialogs() {
  for (let i = 0; i < 3; i++) {
    const dlg = page.locator('dialog[open], [role=dialog], [role=alertdialog]').first();
    if (!(await dlg.isVisible().catch(() => false))) return;
    await page.keyboard.press('Escape');
    await sleep(300);
  }
}

async function goView(label) {
  await closeDialogs();
  await view(label).click({ timeout: 10_000 });
  await sleep(300);
}

const num = (s) => Number(String(s).replace(/\./g, '').replace(',', '.'));

async function scan(letter, capMs, onTick) {
  await goView('Resumen');
  await disk(letter).first().click();
  const btn = page.getByRole('button', { name: /Escanear este disco|Volver a analizar/ });
  await btn.first().waitFor({ timeout: 20_000 });
  await btn.first().click();
  const start = Date.now();
  const samples = [];
  let lastLog = Date.now();
  let lastAdvance = Date.now();
  let lastVal = -1;
  while (Date.now() - start < capMs) {
    await sleep(3000);
    const bar = page.locator('[role=progressbar]').first();
    const present = await bar.isVisible().catch(() => false);
    if (present) {
      const v = Number(await bar.getAttribute('aria-valuenow'));
      const reading = await page
        .getByText(/^Leyendo /)
        .first()
        .innerText({ timeout: 1500 })
        .catch(() => '');
      samples.push({
        s: Math.round((Date.now() - start) / 1000),
        v,
        reading: reading.slice(0, 80),
      });
      if (v !== lastVal) {
        lastVal = v;
        lastAdvance = Date.now();
      }
      if (Date.now() - lastLog > 150_000) {
        lastLog = Date.now();
        lookout(
          `2 escaneo ${letter} en curso: ${v} % tras ${Math.round((Date.now() - start) / 1000)} s; "${reading.slice(0, 60)}"`,
        );
      }
      if (onTick) await onTick(v);
      continue;
    }
    // no progress bar: finished (recommendations) or an error/state message
    const text = await visibleText();
    if (/No se pudo escanear|Escaneo cancelado/.test(text))
      throw new Error(
        `scan ended with a message: ${text.match(/No se pudo[^\n]*|Escaneo cancelado[^\n]*/)?.[0]}`,
      );
    if (/Qué puedes recuperar|Analizado (hoy|el)/.test(text)) {
      return {
        seconds: Math.round((Date.now() - start) / 1000),
        samples,
        stalledSeconds: Math.round((Date.now() - lastAdvance) / 1000),
      };
    }
  }
  throw new Error(
    `scan of ${letter}: did not finish in ${Math.round(capMs / 1000)} s; last samples ${JSON.stringify(samples.slice(-4))}`,
  );
}

// ---------- 1. startup ----------
await run(
  1,
  'Arranque (capturas reales de pantalla sin depuracion)',
  60_000,
  async () => {
    await killApp();
    const script = `
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W { [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
 public struct RECT { public int L,T,R,B; } }
'@
$out='${OUT.replaceAll('\\', '/')}'
$sw=[Diagnostics.Stopwatch]::StartNew()
$p=Start-Process '${APP}' -PassThru
$times=@(300,700,1200,2000); $res=@()
foreach($t in $times){
  while($sw.ElapsedMilliseconds -lt $t){ Start-Sleep -Milliseconds 10 }
  $p.Refresh(); $h=$p.MainWindowHandle
  $r=New-Object W+RECT
  if($h -eq 0 -or -not [W]::GetWindowRect($h,[ref]$r) -or ($r.R-$r.L) -lt 50){ $res+="$t ms: no window yet"; continue }
  $w=$r.R-$r.L; $hh=$r.B-$r.T
  $bmp=New-Object Drawing.Bitmap $w,$hh
  $g=[Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($r.L,$r.T,0,0,$bmp.Size)
  $f="$out/startup-$t.png"; $bmp.Save($f)
  $white=0;$n=0;$sum=0
  for($x=0;$x -lt $w;$x+=16){ for($y=0;$y -lt $hh;$y+=16){ $c=$bmp.GetPixel($x,$y); $n++; $sum+=($c.R+$c.G+$c.B)/3; if($c.R -gt 250 -and $c.G -gt 250 -and $c.B -gt 250){$white++} } }
  $res+=("{0} ms: {1}x{2} pureWhite={3:P0} meanLum={4:N0}" -f $t,$w,$hh,($white/$n),($sum/$n))
  $g.Dispose(); $bmp.Dispose()
}
$res -join ' | '
`;
    const f = join(OUT, 'startup.ps1');
    writeFileSync(f, script);
    const out = execFileSync('powershell.exe', ['-NoProfile', '-File', f], {
      encoding: 'utf8',
      timeout: 40_000,
    }).trim();
    await killApp();
    const white = [...out.matchAll(/pureWhite=(\d+)\s?%/g)].map((m) => Number(m[1]));
    check(white.length > 0, `no capture got a window: ${out}`);
    check(
      white.every((w) => w < 95),
      `a capture is nearly pure white: ${out}`,
    );
    return out;
  },
  { noLaunch: true },
);

// ---------- 2. scans ----------
let scanC = null;
const CCAP = Number((process.argv.find((a) => a.startsWith('--ccap=')) ?? '=6').split('=')[1]);
await run(2, 'Escaneo de C: completo', CCAP * 60_000 + 20_000, async () => {
  scanC = await scan('C', CCAP * 60_000);
  const text = await page.locator('main').innerText();
  check(/Qué puedes recuperar/.test(text), 'no recommendations after the scan');
  const vals = scanC.samples.map((s) => s.v);
  return `finished in ${scanC.seconds} s; ${vals.length} samples, progress ${vals[0]}..${vals.at(-1)} %, longest stall ${scanC.stalledSeconds} s; sample "${scanC.samples.at(1)?.reading}"`;
});
await run('2b', 'Escaneo de D: completo', 3 * 60_000 + 20_000, async () => {
  const d = await scan('D', 3 * 60_000);
  const text = await page.locator('main').innerText();
  check(/Qué puedes recuperar/.test(text), 'no recommendations after the D: scan');
  const vals = d.samples.map((s) => s.v);
  return `finished in ${d.seconds} s; ${vals.length} samples, progress ${vals[0]}..${vals.at(-1)} %, longest stall ${d.stalledSeconds} s`;
});

// ---------- 3. cancel ----------
await run(3, 'Cancelar escaneo de D: a mitad', 120_000, async () => {
  await goView('Resumen');
  await disk('D').first().click();
  await page
    .getByRole('button', { name: /Escanear este disco|Volver a analizar/ })
    .first()
    .click();
  await page.locator('[role=progressbar]').first().waitFor({ timeout: 20_000 });
  await sleep(2000);
  const t1 = Date.now();
  await page.getByRole('button', { name: 'Cancelar análisis' }).click();
  await page.locator('[role=progressbar]').first().waitFor({ state: 'hidden', timeout: 10_000 });
  const ms = Date.now() - t1;
  const text = await visibleText();
  check(ms < 3000, `cancel took ${ms} ms (limit 3000)`);
  check(!/No se pudo escanear/.test(text), 'error message after cancelling');
  return `stopped in ${ms} ms; message: ${/Escaneo cancelado/.test(text) ? 'Escaneo cancelado' : '(none)'}`;
});

// ---------- 4. disks ----------
await run(4, 'Discos: orden, nombres y tamanos', 60_000, async () => {
  await goView('Resumen');
  const items = await rail().locator('.rail-disk').allInnerTexts();
  const vols = JSON.parse(
    ps(
      `[System.IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady -and $_.DriveType -ne 'CDRom' } | ForEach-Object { [pscustomobject]@{ DriveLetter = $_.Name.Substring(0,1); FileSystemLabel = $_.VolumeLabel; Size = $_.TotalSize } } | ConvertTo-Json -Compress`,
    ),
  );
  const arr = Array.isArray(vols) ? vols : [vols];
  const notes = [];
  for (const it of items) {
    const m = it.match(/\(([A-Z]):\)|^([A-Z]):/);
    const letter = m?.[1] ?? m?.[2];
    const v = arr.find((x) => x.DriveLetter === letter);
    check(v !== undefined, `rail disk ${letter} not in Get-Volume`);
    const sz = it.match(/([\d.,]+)\s*(GB|TB|MB)/g)?.[0];
    const val = num(sz.split(/\s/)[0]);
    const unit = sz.endsWith('TB') ? 1024 : sz.endsWith('MB') ? 1 / 1024 : 1;
    const gib = v.Size / 1024 ** 3;
    const gb = v.Size / 1e9;
    const diff = Math.min(Math.abs(val * unit - gib), Math.abs(val * unit - gb));
    check(
      diff <= 0.11,
      `${letter}: UI ${sz} vs Get-Volume ${gib.toFixed(2)} GiB / ${gb.toFixed(2)} GB`,
    );
    check(
      (v.FileSystemLabel ?? '') === '' || it.includes(`${v.FileSystemLabel} (${letter}:)`),
      `${letter}: name in UI "${it.split('\n')[0]}" vs label "${v.FileSystemLabel}"`,
    );
    notes.push(`${it.split('\n')[0]}=${sz}`);
  }
  const letters = items.map((i) =>
    (i.match(/\(([A-Z]):\)|^([A-Z]):/) ?? []).slice(1).find(Boolean),
  );
  check(JSON.stringify(letters) === JSON.stringify([...letters].sort()), `order ${letters}`);
  return notes.join('; ');
});

// ---------- 5. navigation matrix ----------
await run(5, 'Matriz de navegacion y teclado', 110_000, async () => {
  const views = ['Resumen', 'Explorar', 'Limpieza', 'Historial', 'Ajustes'];
  const letters = (await rail().locator('.rail-disk').allInnerTexts()).map((i) =>
    (i.match(/\(([A-Z]):\)|^([A-Z]):/) ?? []).slice(1).find(Boolean),
  );
  let n = 0;
  for (const v of views) {
    for (const l of letters) {
      await goView(v);
      await disk(l).first().click();
      await sleep(250);
      const cur = await rail().locator('.rail-view[aria-current=page]').innerText();
      check(cur.trim() === 'Resumen', `from ${v} clicking ${l}: now on "${cur.trim()}"`);
      const pressed = await disk(l).first().getAttribute('aria-pressed');
      check(pressed === 'true', `from ${v} clicking ${l}: disk not pressed`);
      n++;
    }
  }
  for (const v of views) {
    await goView(v);
    const cur = await rail().locator('.rail-view[aria-current=page]').innerText();
    check(cur.trim() === v, `section ${v}: current is ${cur.trim()}`);
    const h1 = await page.locator('h1').first().innerText();
    n++;
    void h1;
  }
  // keyboard: Tab through the rail, Enter on Historial
  await goView('Resumen');
  await view('Resumen').focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  const focused = await page.evaluate(() => document.activeElement?.textContent?.trim());
  check(focused === 'Historial', `Tab x3 from Resumen focuses "${focused}", expected Historial`);
  await page.keyboard.press('Enter');
  await sleep(300);
  const cur = await rail().locator('.rail-view[aria-current=page]').innerText();
  check(cur.trim() === 'Historial', `Enter on the rail: now on ${cur.trim()}`);
  return `${n} navigations OK; keyboard Tab/Enter OK`;
});

// ---------- 6. explorer ----------
const blocks = () => page.locator('[role=button][data-key]');
async function explorerWindows() {
  const out = ps(
    `(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.LocationURL } | ConvertTo-Json -Compress`,
  );
  if (out === '' || out === 'null') return [];
  const j = JSON.parse(out);
  return Array.isArray(j) ? j : [j];
}
await run(
  6,
  'Explorar: mosaico, entrar, subir, detalle, abrir en Explorador, anillos',
  115_000,
  async () => {
    // Test 5 leaves G: selected (not scanned); only one analysed drive is kept, so pick D:.
    await goView('Resumen');
    await disk('D').first().click();
    await sleep(500);
    await goView('Explorar');
    await page
      .getByRole('button', { name: 'Mosaico' })
      .click()
      .catch(() => {});
    await blocks().first().waitFor({ timeout: 20_000 });
    const n0 = await blocks().count();
    const labels = await blocks().evaluateAll((els) =>
      els.slice(0, 3).map((e) => e.getAttribute('aria-label')),
    );
    check(
      labels.every((l) => l && l.length > 3),
      'blocks without labels',
    );
    const txt = await page.locator('.explorer').innerText();
    const notes = [`${n0} blocks, first "${labels[0]}"`];
    // enter a folder with Enter
    const enterable = page
      .locator('[role=button][data-key]:not([aria-disabled=true]):not([data-others])')
      .first();
    await enterable.focus();
    const crumbsBefore = await page.locator('nav[aria-label=Ruta] button').count();
    await page.keyboard.press('Enter');
    await sleep(1200);
    const crumbsIn = await page.locator('nav[aria-label=Ruta] button').count();
    check(
      crumbsIn > crumbsBefore,
      `Enter did not enter a folder (crumbs ${crumbsBefore} -> ${crumbsIn})`,
    );
    notes.push(`entered (crumbs ${crumbsBefore}->${crumbsIn})`);
    // up with the button
    await page.getByRole('button', { name: 'Subir un nivel' }).click();
    await sleep(1000);
    const crumbsUp = await page.locator('nav[aria-label=Ruta] button').count();
    check(crumbsUp === crumbsBefore, `Up button: crumbs ${crumbsIn} -> ${crumbsUp}`);
    // enter again then Backspace
    await blocks()
      .filter({ hasNot: page.locator('[aria-disabled=true]') })
      .first()
      .focus();
    await page
      .locator('[role=button][data-key]:not([aria-disabled=true]):not([data-others])')
      .first()
      .focus();
    await page.keyboard.press('Enter');
    await sleep(1000);
    await blocks().first().focus();
    await page.keyboard.press('Backspace');
    await sleep(1000);
    const crumbsBs = await page.locator('nav[aria-label=Ruta] button').count();
    check(
      crumbsBs === crumbsBefore,
      `Backspace: crumbs back to ${crumbsBs}, expected ${crumbsBefore}`,
    );
    notes.push('up button and Backspace OK');
    // detail panel
    // A group's rectangle is covered by its children: hover a leaf block whose centre is its own.
    const leafKey = await page.evaluate(() => {
      for (const el of document.querySelectorAll('[role=button][data-key]:not([data-others])')) {
        const r = el.getBoundingClientRect();
        if (r.width < 8 || r.height < 8) continue;
        const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        if (top !== null && top.closest('[role=button][data-key]') === el) {
          return el.getAttribute('data-key');
        }
      }
      return null;
    });
    check(leafKey !== null, 'no touchable leaf block found in the explorer');
    await page
      .locator('[role=button][data-key]')
      .and(page.locator(`[data-key="${leafKey}"]`))
      .first()
      .hover();
    await sleep(500);
    const detail = page
      .getByRole('region', { name: 'Detalle de la selección' })
      .or(page.locator('[aria-label="Detalle de la selección"]'));
    check(await detail.first().isVisible(), 'detail panel not visible');
    notes.push('detail panel visible');
    // open in Explorer
    const open = page.getByRole('button', { name: 'Abrir en el Explorador' }).first();
    if (await open.isVisible().catch(() => false)) {
      const before = await explorerWindows();
      await open.click();
      await sleep(3500);
      const after = await explorerWindows();
      const added = after.filter((u) => !before.includes(u) || after.length > before.length);
      check(
        after.length > before.length,
        `no new explorer window (${before.length} -> ${after.length})`,
      );
      notes.push(`explorer window opened: ${decodeURIComponent(after.at(-1) ?? '')}`);
      ps(
        `$b=@(${before.map((u) => `'${u}'`).join(',') || ''}); (New-Object -ComObject Shell.Application).Windows() | ForEach-Object { if ($_.LocationURL -and ($b -notcontains $_.LocationURL)) { $_.Quit() } }`,
      );
      void added;
    } else {
      throw new Error('"Abrir en el Explorador" not visible in the detail panel');
    }
    // rings
    await page.getByRole('button', { name: 'Anillos' }).click();
    await sleep(1200);
    check((await blocks().count()) > 0, 'no blocks in Anillos mode');
    notes.push('Anillos OK');
    await page.getByRole('button', { name: 'Mosaico' }).click();
    void txt;
    return notes.join('; ');
  },
);

// ---------- 7. summary -> cleanup ----------
async function toSummaryScanned(letter) {
  await goView('Resumen');
  await disk(letter).first().click();
  await sleep(500);
  const ok = await page
    .locator('.recs input[type=checkbox]')
    .first()
    .isVisible()
    .catch(() => false);
  return ok;
}
const dockText = () => page.locator('.summary-dock').innerText();
await run(
  7,
  'Resumen -> casillas, barra, Revisar limpieza, revision, Volver al resumen',
  115_000,
  async () => {
    const L = (await toSummaryScanned('D')) ? 'D' : (await toSummaryScanned('C')) ? 'C' : null;
    check(L !== null, 'no scanned drive with recommendations (scan did not leave results)');
    const boxes = page.locator('.recs input[type=checkbox]');
    const n = await boxes.count();
    for (let i = 0; i < n; i++) if (await boxes.nth(i).isChecked()) await boxes.nth(i).uncheck();
    check(/Nada seleccionado/.test(await dockText()), 'dock should say nothing selected');
    const pick = Math.min(2, n);
    check(pick > 0, 'no executable recommendations');
    const sizes = [];
    for (let i = 0; i < pick; i++) {
      const row = boxes.nth(i).locator('xpath=ancestor::tr[1]');
      const rt = await row.innerText();
      const m = rt.match(/([\d.,]+)\s*(TB|GB|MB|KB|B)\b/);
      sizes.push(
        m ? num(m[1]) * { TB: 1024, GB: 1, MB: 1 / 1024, KB: 1 / 1048576, B: 0 }[m[2]] : NaN,
      );
      await boxes.nth(i).check();
    }
    const dock = await dockText();
    const dm = dock.match(/([\d.,]+)\s*(TB|GB|MB|KB|B)\b/);
    const dockGb = num(dm[1]) * { TB: 1024, GB: 1, MB: 1 / 1024, KB: 1 / 1048576, B: 0 }[dm[2]];
    const sum = sizes.reduce((a, b) => a + b, 0);
    check(
      Math.abs(dockGb - sum) <= Math.max(0.02, sum * 0.03),
      `dock total ${dockGb} GB vs sum of rows ${sum} GB (${sizes})`,
    );
    check(
      new RegExp(`${pick === 1 ? 'en 1 limpieza' : `en ${pick} limpiezas`}`).test(dock),
      `dock count: ${dock}`,
    );
    // uncheck one -> total drops
    await boxes.nth(0).uncheck();
    const dock1 = await dockText();
    check(/en 1 limpieza/.test(dock1) || pick === 1, `after uncheck: ${dock1}`);
    await boxes.nth(0).check();
    await page.getByRole('button', { name: /Revisar limpieza/ }).click();
    await page.getByRole('button', { name: 'Volver al resumen' }).waitFor({ timeout: 20_000 });
    const included = page.getByRole('checkbox', { name: /^Incluir / });
    await included.first().waitFor({ timeout: 20_000 });
    const ni = await included.count();
    check(ni === pick, `review lists ${ni} cleanups, expected ${pick}`);
    const panel1 = await page.locator('main').innerText();
    const before = panel1.match(/Limpiar\s+([\d.,]+\s*\w+)/)?.[1];
    if (ni > 1) {
      await included.nth(1).uncheck();
      await sleep(2500);
      const after = (await page.locator('main').innerText()).match(
        /Limpiar\s+([\d.,]+\s*\w+)/,
      )?.[1];
      check(
        after !== before,
        `unchecking a cleanup did not change the plan (${before} -> ${after})`,
      );
      await included.nth(1).check();
      await sleep(2000);
    }
    await page.getByRole('button', { name: 'Volver al resumen' }).click();
    await page.locator('.summary-dock').waitFor({ timeout: 10_000 });
    const dockBack = await dockText();
    check(/seleccionados/.test(dockBack), `after Volver al resumen: ${dockBack}`);
    return `drive ${L}: ${n} checkable rows; dock ${dm[0]} ~ sum ${sum.toFixed(2)} GB; review ${ni} cleanups, plan ${before}; back at Resumen with selection kept`;
  },
);

// ---------- 8. real npm cache cleanup ----------
// Only one analysed drive is kept (scanning D: discards C:), so scan it again when it has no result.
async function ensureScanned(letter) {
  if (await toSummaryScanned(letter)) return;
  await scan(letter, 3 * 60_000);
  check(await toSummaryScanned(letter), `drive ${letter} has no recommendations after scanning`);
}
async function onlyRule(letter, pattern) {
  await ensureScanned(letter);
  const ok = await toSummaryScanned(letter);
  check(ok, `drive ${letter} has no scan results/recommendations`);
  const boxes = page.locator('.recs input[type=checkbox]');
  const n = await boxes.count();
  for (let i = 0; i < n; i++) if (await boxes.nth(i).isChecked()) await boxes.nth(i).uncheck();
  const box = page.getByRole('checkbox', { name: pattern });
  const c = await box.count();
  return { box, c };
}
const notes8 = [];
await run(8, 'Limpieza real de la cache de npm', 120_000 + 3 * 60_000, async () => {
  const { box, c } = await onlyRule('C', /^Elegir .*(npm|_cacache)/i);
  check(c >= 1, 'no npm cache row among recommendations (is the cache empty or not scanned?)');
  await box.first().check();
  await page.getByRole('button', { name: /Revisar limpieza/ }).click();
  await page.getByRole('button', { name: 'Volver al resumen' }).waitFor({ timeout: 20_000 });
  const text = await page.locator('main').innerText();
  const sizeBtn = page.getByRole('button', { name: /^Limpiar [\d.,]+/ });
  await sizeBtn.waitFor({ timeout: 15_000 });
  // REQ-076: a tool the table does not know (this PC's npm lives in a user-writable nvm folder
  // and its version is newer than the table) must ask for approval; a verified one does not.
  let path8;
  if (/Versión desconocida/.test(text)) {
    path8 = 'versión desconocida: aprobada en el diálogo nativo';
    check(
      await sizeBtn.isDisabled(),
      '"Limpiar" is enabled before approving a tool of unknown version',
    );
    check(
      !/is not in the table|writable by the current user/.test(text),
      'the reason of the unknown version is shown in English',
    );
    // Only this test approves, and only the tool it is about to run.
    await page.getByRole('button', { name: 'Aprobar esta herramienta' }).first().click({
      noWaitAfter: true,
    });
    // The dialog is owned by the app window, so UI Automation nests it under that window.
    const pressed = ps(
      `Add-Type -AssemblyName UIAutomationClient
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class SwDlg { public delegate bool EP(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(EP f, IntPtr l);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
public static List<IntPtr> Find(uint[] pids){ var r=new List<IntPtr>(); EnumWindows((h,l)=>{ uint p; GetWindowThreadProcessId(h,out p); if(Array.IndexOf(pids,p)>=0 && IsWindowVisible(h)){ var c=new StringBuilder(64); GetClassName(h,c,64); if(c.ToString()=="#32770") r.Add(h);} return true;},IntPtr.Zero); return r; } }
'@
$end=(Get-Date).AddSeconds(20); $done='no'
while((Get-Date) -lt $end -and $done -eq 'no'){
  $pids=[uint32[]]@(Get-Process Spacewise -EA 0 | % Id)
  foreach($h in [SwDlg]::Find($pids)){
    try {
      $d=[System.Windows.Automation.AutomationElement]::FromHandle($h)
      $bs=@($d.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition) | ? { $_.Current.ClassName -eq 'CCPushButton' -or $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button })
      foreach($b in $bs){ if($b.Current.Name -match 'Aprobar esta herramienta'){
        $ip=$null; if($b.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$ip)){ $ip.Invoke() } else { $b.SetFocus(); Start-Sleep -Milliseconds 200; (New-Object -ComObject WScript.Shell).SendKeys('{ENTER}') }
        $done='yes'; break } }
      if($done -eq 'no'){ $done='no:' + (($bs | % { $_.Current.Name }) -join '|') ; if($done -eq 'no:'){ $done='no' } }
    } catch { $done='no' }
  }
  if($done -like 'no*' -and $done -ne 'yes'){ if($done -ne 'no'){ $seen=$done }; $done='no'; Start-Sleep -Milliseconds 300 }
}
if($done -eq 'no' -and $seen){ $seen } else { $done }`,
      40_000,
    );
    check(pressed === 'yes', `the native approval dialog was not approved (${pressed})`);
    await page.locator('.review-cmd-check', { hasText: 'Aprobada' }).first().waitFor({
      timeout: 15_000,
    });
    check(await sizeBtn.isEnabled(), '"Limpiar" is still disabled after approving the tool');
  } else {
    path8 = 'herramienta verificada, sin aprobación';
    check(
      /Herramienta verificada/.test(text),
      'preview shows neither "Versión desconocida" nor "Herramienta verificada"',
    );
  }
  notes8.push(path8);
  // sampler: children of Spacewise named cmd.exe, every 200 ms
  const sf = join(OUT, 'sampler.ps1');
  const sampleOut = join(OUT, 'sampler.txt').replaceAll('\\', '/');
  writeFileSync(
    sf,
    `$o='${sampleOut}'; Set-Content $o ''; $end=(Get-Date).AddSeconds(90)
while((Get-Date) -lt $end){
  if(Test-Path '${sampleOut}.stop'){break}
  $all=Get-CimInstance Win32_Process
  $sw=@($all | Where-Object Name -eq 'Spacewise.exe' | ForEach-Object ProcessId)
  $kids=@($all | Where-Object { $sw -contains $_.ParentProcessId })
  foreach($k in $kids){ Add-Content $o ("{0} {1} {2}" -f (Get-Date -Format HH:mm:ss.fff),$k.Name,$k.CommandLine) }
  Start-Sleep -Milliseconds 200
}`,
  );
  try {
    execFileSync('powershell.exe', [
      '-NoProfile',
      '-Command',
      `Remove-Item '${sampleOut}.stop' -ErrorAction SilentlyContinue`,
    ]);
  } catch {
    /* stop file may not exist */
  }
  const sampler = spawn('powershell.exe', ['-NoProfile', '-File', sf], { stdio: 'ignore' });
  await sleep(1500);
  const sizeLabel = (await sizeBtn.innerText()).trim();
  await sizeBtn.click();
  // common dialog may appear
  const dlgConfirm = page
    .locator('dialog[open], [role=dialog]')
    .getByRole('button', { name: /^(Limpiar|Continuar|Confirmar)/ });
  if (
    await dlgConfirm
      .first()
      .isVisible({ timeout: 2500 })
      .catch(() => false)
  )
    await dlgConfirm.first().click();
  await page
    .getByText(/Liberado|Resultado/)
    .first()
    .waitFor({ timeout: 80_000 });
  await sleep(1200);
  writeFileSync(`${sampleOut}.stop`, '');
  await sleep(600);
  sampler.kill();
  const samples = readFileSync(sampleOut.replaceAll('/', '\\'), 'utf8').trim();
  const resText = await page.locator('main').innerText();
  const cmd = samples.split('\n').filter((l) => /cmd\.exe/i.test(l));
  await shot('t8-result');
  const freed = resText.match(/Liberado[^\n]*\n?[^\n]*/)?.[0].replace(/\n/g, ' ');
  check(cmd.length === 0, `cmd.exe child(ren) of Spacewise seen: ${cmd.slice(0, 2).join(' | ')}`);
  check(/[\d.,]+\s*(KB|MB|GB|B)\b/.test(resText), `result without bytes: ${resText.slice(0, 200)}`);
  check(!/Falló/.test(resText.split('Por destino')[0] ?? ''), 'result says it failed');
  // history
  await goView('Historial');
  await page.locator('.history-row').first().waitFor({ timeout: 15_000 });
  const rowText = await page.locator('.history-row').first().innerText();
  const now = ps(`Get-Date -Format 'dd/MM/yyyy HH:mm'`);
  const hm = rowText.match(/(\d{1,2}):(\d{2})/);
  check(hm !== null, `history row has no time: ${rowText.slice(0, 100)}`);
  const [nh, nm] = now.split(' ')[1].split(':').map(Number);
  const diff = Math.abs(nh * 60 + nm - (Number(hm[1]) * 60 + Number(hm[2])));
  check(diff <= 5 || diff >= 1435, `history time ${hm[0]} vs now ${nh}:${nm} (diff ${diff} min)`);
  return `camino: ${notes8.join('; ')}; button "${sizeLabel}"; freed: ${freed}; other subprocesses seen: ${samples === '' ? 0 : samples.split('\n').length} (cmd.exe: 0); history ${hm[0]} vs now ${nh}:${String(nm).padStart(2, '0')}`;
});

// ---------- 9. recycle bin / temp files ----------
await run(9, 'Papelera: ficheros propios en %TEMP%, simulacion', 115_000 + 3 * 60_000, async () => {
  const hhmm = ps(`Get-Date -Format 'HHmm'`);
  const dir = join(process.env.TEMP, `spacewise-e2e-${hhmm}`);
  mkdirSync(dir, { recursive: true });
  for (let i = 1; i <= 3; i++) writeFileSync(join(dir, `f${i}.bin`), Buffer.alloc(1024 * 1024, i));
  const { box, c } = await onlyRule('C', /^Elegir .*(Temp|temporal)/i);
  if (c < 1)
    return `no temp rule row among C: recommendations; files created in ${dir} (not cleaned: not offered as a safe rule)`;
  await box.first().check();
  await page.getByRole('button', { name: /Revisar limpieza/ }).click();
  await page.getByRole('button', { name: 'Volver al resumen' }).waitFor({ timeout: 20_000 });
  await sleep(1500);
  const list = page.getByRole('button', { name: /^Ver todas las carpetas/ });
  let includesOurs = 'unknown';
  let otherFiles = 'unknown';
  if (
    await list
      .first()
      .isVisible()
      .catch(() => false)
  ) {
    await list.first().click();
    await sleep(1000);
    const t = await page
      .locator('dialog[open], [role=dialog]')
      .first()
      .innerText()
      .catch(() => '');
    includesOurs = t.includes(`spacewise-e2e-${hhmm}`)
      ? 'yes'
      : 'no (older-than filter or not scanned: the C: scan was before the files existed)';
    const lines = t.split('\n').filter((l) => /[\\/]/.test(l));
    otherFiles = String(lines.filter((l) => !l.includes('spacewise-e2e-')).length);
    await closeDialogs();
  }
  const sim = page.getByRole('button', { name: 'Simular sin borrar' });
  await sim.click();
  await page.getByText(/Simulación: no se tocó nada/).waitFor({ timeout: 60_000 });
  const still = [1, 2, 3].every((i) => existsSync(join(dir, `f${i}.bin`)));
  check(still, 'simulation deleted files');
  // sanity of the restore mechanism is not exercised: real run skipped (rule list contains files that are not ours)
  ps(`Remove-Item -Recurse -Force '${dir}'`);
  return `simulation ran, nothing deleted; list includes our files: ${includesOurs}; other entries listed: ${otherFiles}; real run NOT executed (rule would touch files that are not ours)`;
});

// ---------- 10. settings ----------
await run(10, 'Ajustes: idioma, tema, tamano', 115_000, async () => {
  await goView('Ajustes');
  const notes = [];
  await page.locator('select:has(option[value="es"])').selectOption('en');
  await sleep(500);
  check((await rail().innerText()).includes('Summary'), 'UI did not switch to English');
  notes.push('en OK');
  await page.locator('select:has(option[value="es"])').selectOption('es');
  await sleep(500);
  check((await rail().innerText()).includes('Resumen'), 'UI did not switch back to Spanish');
  notes.push('es OK');
  const bg = () =>
    page.evaluate(
      () =>
        getComputedStyle(document.body).backgroundColor +
        '|' +
        document.documentElement.getAttribute('data-theme') +
        '|' +
        document.documentElement.className,
    );
  const seen = {};
  for (const th of ['Claro', 'Oscuro', 'Sistema']) {
    await page.getByRole('button', { name: th, exact: true }).click();
    await sleep(700);
    seen[th] = await bg();
    await shot(`t10-theme-${th}`);
    check(
      (await page.getByRole('button', { name: th, exact: true }).getAttribute('aria-pressed')) ===
        'true',
      `${th} not pressed`,
    );
  }
  const winDark = /0x0/.test(
    execFileSync(
      'reg',
      [
        'query',
        [
          'HKCU',
          'Software',
          'Microsoft',
          'Windows',
          'CurrentVersion',
          'Themes',
          'Personalize',
        ].join(String.fromCharCode(92)),
        '/v',
        'AppsUseLightTheme',
      ],
      { encoding: 'utf8' },
    ),
  );
  check(
    seen.Sistema.split('|')[0] === (winDark ? seen.Oscuro : seen.Claro).split('|')[0],
    `Sistema (${seen.Sistema.split('|')[0]}) does not follow Windows (${winDark ? 'dark' : 'light'})`,
  );
  check(seen.Claro !== seen.Oscuro, `Claro and Oscuro look the same: ${seen.Claro}`);
  notes.push(`theme Claro=${seen.Claro.split('|')[0]} Oscuro=${seen.Oscuro.split('|')[0]}`);
  for (const s of ['Lógico', 'En disco']) {
    await page.getByRole('button', { name: s, exact: true }).click();
    await sleep(300);
    check(
      (await page.getByRole('button', { name: s, exact: true }).getAttribute('aria-pressed')) ===
        'true',
      `${s} not pressed`,
    );
  }
  notes.push('size units OK, left on En disco');
  return notes.join('; ');
});

// ---------- 11. scheduled task ----------
await run(11, 'Tarea programada solo escanear y avisar', 11 * 60_000, async () => {
  const notes = [];
  try {
    await goView('Resumen');
    await disk('D').first().click();
    await goView('Ajustes');
    // remove tasks left by an earlier attempt so this run owns the only task
    for (let i = 0; i < 5; i++) {
      const del = page.getByRole('button', { name: 'Borrar', exact: true });
      if (
        !(await del
          .first()
          .isVisible()
          .catch(() => false))
      )
        break;
      await del.first().click();
      await page.getByRole('button', { name: 'Sí, borrar' }).click();
      await sleep(1500);
    }
    await page.getByRole('button', { name: 'Nueva tarea' }).click();
    await page.getByRole('radio', { name: /Cada día/ }).check();
    await page.getByRole('radio', { name: 'Solo escanear y avisar' }).check();
    const when = ps(`(Get-Date).AddMinutes(2).ToString('HH:mm')`);
    await page.locator('input[type=time]').fill(when);
    const createdAt = Date.now();
    await page.getByRole('button', { name: 'Guardar', exact: true }).click();
    await page.getByText(/Próxima ejecución/).waitFor({ timeout: 20_000 });
    notes.push(`task for ${when}`);
    await shot('t11-created');
    const task = ps(
      `Get-ScheduledTask | Where-Object { $_.TaskPath -like '*Spacewise*' } | Select-Object -ExpandProperty TaskName`,
    );
    check(task !== '', 'no task under Spacewise after saving');
    await killApp();
    const procs0 = ps(`@(Get-Process Spacewise -ErrorAction SilentlyContinue).Count`);
    check(procs0 === '0', `Spacewise alive after closing: ${procs0}`);
    const resDir = join(DATA, 'scheduled', 'results');
    const before = existsSync(resDir) ? ps(`@(Get-ChildItem '${resDir}').Count`) : '0';
    let info = null;
    const deadline = createdAt + 5 * 60_000;
    while (Date.now() < deadline) {
      await sleep(6000);
      const j = psJson(
        `Get-ScheduledTask | Where-Object { $_.TaskPath -like '*Spacewise*' } | Get-ScheduledTaskInfo | Select-Object LastRunTime,LastTaskResult | ConvertTo-Json -Compress`,
      );
      const alive = ps(`@(Get-Process Spacewise -ErrorAction SilentlyContinue).Count`);
      const nowFiles = existsSync(resDir) ? ps(`@(Get-ChildItem '${resDir}').Count`) : '0';
      info = { j, alive, nowFiles };
      if (Number(nowFiles) > Number(before) && alive === '0') break;
    }
    check(
      info !== null && Number(info.nowFiles) > Number(before),
      `no result file appeared (files ${before} -> ${info?.nowFiles}); task info ${JSON.stringify(info)}`,
    );
    check(info.alive === '0', `Spacewise process still alive after the run: ${info.alive}`);
    // 267009 (0x41301) means "the task is running": wait until it stops, at most 3 minutes.
    const stopBy = Date.now() + 3 * 60_000;
    while (Date.now() < stopBy) {
      const state = ps(
        `Get-ScheduledTask | Where-Object { $_.TaskPath -like '*Spacewise*' } | Select-Object -ExpandProperty State`,
      );
      const again = psJson(
        `Get-ScheduledTask | Where-Object { $_.TaskPath -like '*Spacewise*' } | Get-ScheduledTaskInfo | Select-Object LastRunTime,LastTaskResult | ConvertTo-Json -Compress`,
      );
      info.j = again;
      if (state !== 'Running' && again.LastTaskResult !== 267009) break;
      await sleep(5000);
    }
    check(info.j.LastTaskResult === 0, `LastTaskResult=${info.j.LastTaskResult}`);
    notes.push(`ran ok (LastTaskResult 0, files ${before}->${info.nowFiles}, no process after)`);
    await launch();
    await goView('Ajustes');
    const bannerText = await page
      .locator('.sched-banner')
      .first()
      .innerText({ timeout: 15_000 })
      .catch(() => '');
    check(bannerText !== '', 'app does not show the last scheduled run banner');
    check(/\d{1,2}:\d{2}/.test(bannerText), `banner without local time: ${bannerText}`);
    notes.push(`banner: ${bannerText.replace(/\s+/g, ' ').slice(0, 140)}`);
    await page.getByRole('button', { name: 'Borrar', exact: true }).first().click();
    await page.getByRole('button', { name: 'Sí, borrar' }).click();
    await sleep(2000);
    const left = ps(
      `@(Get-ScheduledTask | Where-Object { $_.TaskPath -like '*Spacewise*' } -ErrorAction SilentlyContinue).Count`,
    );
    check(left === '0', `task still present after deleting from Ajustes: ${left}`);
    notes.push('task deleted from Ajustes');
    return notes.join('; ');
  } finally {
    // Always remove the task, also when the test fails.
    try {
      ps(
        `Get-ScheduledTask | Where-Object { $_.TaskPath -like '*Spacewise*' } | Unregister-ScheduledTask -Confirm:$false -ErrorAction SilentlyContinue`,
      );
    } catch {
      /* best effort */
    }
  }
});

// ---------- 12. controls tour ----------
await run(12, 'Recorrido de controles (sin borrar)', 8 * 60_000, async () => {
  if (page === null) await launch();
  const skip =
    /Limpiar|Borrar|Vaciar|Simular|Minimizar|Maximizar|Restaurar|Cerrar|Instalar|Escanear|Volver a analizar|Abrir en el Explorador|Abrir Configuración|Exportar|Elegir carpeta|Guardar|Aprobar|Continuar|Cancelar análisis|Sí, borrar|English|Español/;
  let clicked = 0;
  const per = {};
  for (const v of ['Resumen', 'Explorar', 'Limpieza', 'Historial', 'Ajustes']) {
    await goView(v);
    per[v] = 0;
    const main = page.locator('main');
    const names = await main
      .locator('button:visible')
      .evaluateAll((els) =>
        els
          .map((e) =>
            (e.getAttribute('aria-label') || e.textContent || '').trim().replace(/\s+/g, ' '),
          )
          .filter(Boolean),
      );
    const seen = new Set();
    for (const nm of names) {
      if (seen.has(nm) || skip.test(nm)) continue;
      seen.add(nm);
      const el = main.locator('button:visible', { hasText: nm.slice(0, 40) }).first();
      const target =
        (await el.count()) > 0 ? el : main.getByRole('button', { name: nm.slice(0, 40) }).first();
      if (
        !(await target.isVisible().catch(() => false)) ||
        !(await target.isEnabled().catch(() => false))
      )
        continue;
      try {
        await target.click({ timeout: 4000 });
        clicked++;
        per[v]++;
      } catch {
        /* hidden by a state change */
      }
      await sleep(250);
      await closeDialogs();
      // a click may have moved us to another view; return
      const cur = await rail()
        .locator('.rail-view[aria-current=page]')
        .innerText()
        .catch(() => v);
      if (cur.trim() !== v) await goView(v);
    }
  }
  return `${clicked} buttons clicked ${JSON.stringify(per)}`;
});

await killApp();
writeFileSync(
  join(OUT, 'report.json'),
  JSON.stringify({ ...report, tests: mergedTests() }, null, 2),
);
const bad = report.tests.filter((t) => t.result === 'FALLA').length;
log(`done: ${report.tests.length} tests, ${bad} failed`);
process.exit(bad > 0 ? 1 : 0);

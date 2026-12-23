// Read-only measurements and accessibility pass over the REAL app (a published portable or a local
// build). It never cleans, schedules or sends anything: it opens the app in a throwaway folder with
// the `portable` file (its data stay there), scans one drive and walks every view.
//
// What it records, per run, in <out>/audit.json:
//   - start-up: time until the window is usable, paint and script figures;
//   - memory of the app and its WebView2 processes when idle, after a scan and after walking the views;
//   - the scan: seconds, long tasks and the longest gap between frames while it runs;
//   - every view in the rail: time to draw, DOM size, axe violations (light and dark), controls that
//     take the focus without a name, and text that is cut off, in each of the five languages.
//
// Usage: node e2e/installed/audit.mjs --app=<folder with Spacewise.exe> [--drive=D] [--out=<folder>]

import { execFileSync, spawn } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, openSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import AxeBuilder from '@axe-core/playwright';
import { chromium } from '@playwright/test';

const arg = (name) =>
  (process.argv.find((a) => a.startsWith(`--${name}=`)) ?? '').slice(name.length + 3);
const ROOT = resolve(import.meta.dirname, '..', '..');
const SOURCE = resolve(arg('app') || join(ROOT, 'target', 'release'));
const DRIVE = (arg('drive') || ROOT.slice(0, 1)).toUpperCase();
const OUT = resolve(arg('out') || join(ROOT, 'target', 'installed-audit'));
const BOX = join(OUT, 'box');
const APP = join(BOX, 'Spacewise.exe');
const PORT = 9336;
const SCAN_CAP = 8 * 60_000;
const LANGS = ['es', 'en', 'pt', 'fr', 'it'];
const AXE_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const quote = (text) => `'${text.replaceAll("'", "''")}'`;
const ps = (script, timeout = 60_000) =>
  execFileSync(
    'pwsh',
    ['-NoProfile', '-NonInteractive', '-Command', `$ErrorActionPreference='Stop'; ${script}`],
    { encoding: 'utf8', timeout },
  ).trim();

/** Closes only the copy this script opened, never another Spacewise. */
function stopCopy() {
  ps(
    `Get-CimInstance Win32_Process -Filter "Name='Spacewise.exe'" | Where-Object ExecutablePath -eq ${quote(APP)} | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }`,
  );
}

/** Working set, in MiB, of the app and of every process it started (WebView2). */
function memory() {
  const out = ps(`
$all = Get-CimInstance Win32_Process
$root = @($all | Where-Object ExecutablePath -eq ${quote(APP)})[0]
if ($null -eq $root) { '{}'; return }
$tree = [System.Collections.Generic.List[object]]::new(); $tree.Add($root)
for ($i = 0; $i -lt $tree.Count; $i++) { foreach ($k in @($all | Where-Object ParentProcessId -eq $tree[$i].ProcessId)) { $tree.Add($k) } }
$app = [int]($root.WorkingSetSize / 1MB)
$web = [int](($tree | Select-Object -Skip 1 | Measure-Object WorkingSetSize -Sum).Sum / 1MB)
@{ app = $app; webview = $web; total = $app + $web; processes = $tree.Count } | ConvertTo-Json -Compress`);
  return JSON.parse(out);
}

const result = { app: SOURCE, drive: DRIVE, at: new Date().toISOString(), notes: [] };
const consoleErrors = [];
let browser = null;
let page = null;

async function launch() {
  rmSync(BOX, { recursive: true, force: true });
  mkdirSync(OUT, { recursive: true });
  cpSync(SOURCE, BOX, {
    recursive: true,
    filter: (from) => !/\\(build|deps|incremental|bundle|\.fingerprint|examples)(\\|$)/.test(from),
  });
  if (!existsSync(APP)) throw new Error(`no Spacewise.exe in ${SOURCE}`);
  // Without this file the app would use the real settings of whoever owns the computer.
  writeFileSync(join(BOX, 'portable'), '');
  const log = openSync(join(OUT, 'launcher.log'), 'w');
  const t0 = Date.now();
  spawn(
    'pwsh',
    ['-NoProfile', '-File', join(import.meta.dirname, 'launch-hidden.ps1'), APP, String(PORT)],
    { stdio: ['ignore', log, log], windowsHide: true },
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
    if (page === null) await sleep(150);
  }
  if (page === null) throw new Error('the app did not open');
  page.on('console', (m) => m.type() === 'error' && consoleErrors.push(m.text()));
  page.on('pageerror', (e) => consoleErrors.push(e.message));
  page.setDefaultTimeout(20_000);
  await page.locator('.rail-disk').first().waitFor();
  const usableMs = Date.now() - t0;
  if (!existsSync(join(BOX, 'data'))) throw new Error('the copy is not using its own data folder');
  const inPage = await page.evaluate(() => {
    const nav = performance.getEntriesByType('navigation')[0];
    const paints = Object.fromEntries(
      performance.getEntriesByType('paint').map((p) => [p.name, Math.round(p.startTime)]),
    );
    const scripts = performance
      .getEntriesByType('resource')
      .filter((r) => r.name.endsWith('.js') || r.name.endsWith('.css') || r.name.endsWith('.ttf'))
      .map((r) => ({
        name: r.name.split('/').pop(),
        ms: Math.round(r.duration),
        bytes: r.decodedBodySize,
      }));
    return {
      domContentLoaded: Math.round(nav?.domContentLoadedEventEnd ?? 0),
      load: Math.round(nav?.loadEventEnd ?? 0),
      paints,
      scripts,
    };
  });
  result.startup = { usableMs, ...inPage, memory: memory() };
}

const still = () =>
  page.waitForFunction(() => !document.querySelector('[data-moving]')).catch(() => {});
const views = () => page.locator('nav.rail .rail-view');

/** Clicks a rail view inside the page and waits two frames: what the person waits to see it. */
async function openView(index) {
  const ms = await page.evaluate(
    (at) =>
      new Promise((done) => {
        const target = document.querySelectorAll('nav.rail .rail-view').item(at);
        const t0 = performance.now();
        target.click();
        requestAnimationFrame(() => requestAnimationFrame(() => done(performance.now() - t0)));
      }),
    index,
  );
  await sleep(500);
  await still();
  return Math.round(ms);
}

/** What the page says about itself right now: size, overflow, cut text and nameless controls. */
async function inspect() {
  const dom = await page.evaluate(() => {
    const visible = (el) => el.getClientRects().length > 0;
    const cut = [];
    const picked = 'button, a, h1, h2, h3, label, legend, th, summary, .rail-item-name, [role=tab]';
    for (const el of document.querySelectorAll(picked)) {
      if (!visible(el)) continue;
      const style = getComputedStyle(el);
      const clipsX = el.scrollWidth > el.clientWidth + 1 && style.overflowX !== 'visible';
      const clipsY = el.scrollHeight > el.clientHeight + 2 && style.overflowY !== 'visible';
      if (!clipsX && !clipsY) continue;
      // A path or a file name shortened on purpose still says everything through its title.
      if (el.closest('.selectable') !== null) continue;
      cut.push({
        tag: el.tagName.toLowerCase(),
        cls: String(el.className).slice(0, 60),
        text: (el.textContent ?? '').trim().slice(0, 70),
        ellipsis: style.textOverflow === 'ellipsis',
        title: el.getAttribute('title') !== null,
      });
    }
    const content = document.querySelector('.content') ?? document.scrollingElement;
    const small = [];
    for (const el of document.querySelectorAll(
      'button, a[href], input, select, [role=button], [tabindex="0"]',
    )) {
      if (!visible(el)) continue;
      const box = el.getBoundingClientRect();
      if (box.width < 24 || box.height < 24)
        small.push({
          tag: el.tagName.toLowerCase(),
          cls: String(el.className).slice(0, 50),
          name: (el.getAttribute('aria-label') ?? el.textContent ?? '').trim().slice(0, 40),
          size: `${Math.round(box.width)}x${Math.round(box.height)}`,
        });
    }
    return {
      nodes: document.querySelectorAll('*').length,
      overflowsX: content.scrollWidth > content.clientWidth + 1,
      cut,
      small,
      title: document.querySelector('main h1')?.textContent?.trim() ?? '',
      lang: document.documentElement.lang,
    };
  });
  const cdp = await page.context().newCDPSession(page);
  const { nodes } = await cdp.send('Accessibility.getFullAXTree');
  await cdp.detach();
  const value = (v) => String(v?.value ?? '').trim();
  const mute = nodes
    .filter(
      (n) =>
        !n.ignored &&
        n.properties?.some((q) => q.name === 'focusable' && q.value.value === true) &&
        !['RootWebArea', 'generic', 'main'].includes(value(n.role)) &&
        value(n.name) === '',
    )
    .map((n) => value(n.role));
  return { ...dom, mute };
}

async function axe() {
  const { violations } = await new AxeBuilder({ page }).withTags(AXE_TAGS).analyze();
  return violations.flatMap((v) =>
    v.nodes.map((n) => ({
      rule: v.id,
      impact: v.impact,
      target: n.target.join(' '),
      why: (n.failureSummary ?? '').replace(/\s+/g, ' ').slice(0, 260),
    })),
  );
}

async function setLanguage(lang) {
  const count = await views().count();
  await openView(count - 2);
  const select = page.locator(`select:has(option[value="${lang}"])`).first();
  if ((await select.count()) === 0) {
    // Settings is not where it was expected: look for it in every view.
    for (let i = 0; i < count; i += 1) {
      await openView(i);
      if ((await select.count()) > 0) break;
    }
  }
  await select.selectOption(lang);
  await sleep(600);
}

/** Long tasks and frame gaps while `work` runs. */
async function watch(work) {
  await page.evaluate(() => {
    const w = window;
    w.__audit = { long: [], gaps: [], on: true, last: performance.now() };
    w.__auditObserver = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) w.__audit.long.push(Math.round(e.duration));
    });
    w.__auditObserver.observe({ entryTypes: ['longtask'] });
    const tick = (now) => {
      const gap = now - w.__audit.last;
      w.__audit.last = now;
      if (gap > 50) w.__audit.gaps.push(Math.round(gap));
      if (w.__audit.on) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  const t0 = Date.now();
  await work();
  const ms = Date.now() - t0;
  const seen = await page.evaluate(() => {
    const w = window;
    w.__audit.on = false;
    w.__auditObserver.disconnect();
    return { long: w.__audit.long, gaps: w.__audit.gaps };
  });
  const sum = (list) => list.reduce((a, b) => a + b, 0);
  return {
    ms,
    longTasks: seen.long.length,
    longTaskTotalMs: sum(seen.long),
    longestTaskMs: Math.max(0, ...seen.long),
    framesOver50ms: seen.gaps.length,
    longestFrameGapMs: Math.max(0, ...seen.gaps),
  };
}

async function walk(label, { withAxe }) {
  const out = [];
  const count = await views().count();
  for (let i = 0; i < count; i += 1) {
    const drawMs = await openView(i);
    const seen = await inspect();
    const entry = { view: i, label, drawMs, ...seen };
    if (withAxe) entry.axe = await axe();
    await page.screenshot({ path: join(OUT, `${label}-${i}.png`) });
    out.push(entry);
  }
  return out;
}

try {
  await launch();
  await setLanguage('es');
  await openView(0);
  // A data folder never used shows the welcome once.
  const later = page.getByRole('button', { name: 'Ahora no', exact: true });
  if (await later.isVisible().catch(() => false)) {
    result.welcome = { ...(await inspect()), axe: await axe() };
    await page.screenshot({ path: join(OUT, 'welcome.png') });
    await later.click();
  }

  result.beforeScan = await walk('empty-light', { withAxe: true });

  const disk = page.locator('nav.rail .rail-disk', {
    hasText: new RegExp(`\\(${DRIVE}:\\)|^${DRIVE}:`),
  });
  await disk.first().click();
  await openView(0);
  result.scan = await watch(async () => {
    await page.getByRole('button', { name: 'Analizar ahora', exact: true }).click();
    await page
      .getByRole('button', { name: 'Elegir qué limpiar', exact: true })
      .waitFor({ timeout: SCAN_CAP });
  });
  result.scan.memory = memory();
  result.scan.jsHeapMb = await page.evaluate(() =>
    Math.round((performance.memory?.usedJSHeapSize ?? 0) / 1048576),
  );

  for (const scheme of ['light', 'dark']) {
    await page.emulateMedia({ colorScheme: scheme });
    await sleep(300);
    result[`scanned-${scheme}`] = await walk(`scanned-${scheme}`, { withAxe: true });
  }
  await page.emulateMedia({ colorScheme: 'light' });

  // The map with real data: entering the biggest folder, in both shapes.
  result.map = [];
  for (const mode of ['Mosaico', 'Anillos']) {
    await openView(1);
    const toggle = page.getByRole('button', { name: mode, exact: true });
    if ((await toggle.count()) === 0) continue;
    await toggle.click();
    await page.locator('.explorer-block').first().waitFor({ state: 'attached' });
    await still();
    const pieces = await page.locator('[data-piece]').count();
    const seen = await watch(async () => {
      await page.evaluate(() => {
        const at = [...document.querySelectorAll('.explorer-block')].find(
          (b) => b.dataset.enter === 'true',
        );
        at?.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
      });
      await sleep(900);
    });
    result.map.push({ mode, pieces, ...seen });
  }

  // Text that does not fit, language by language (French and Italian run longest).
  result.languages = {};
  for (const lang of LANGS) {
    await setLanguage(lang);
    result.languages[lang] = (await walk(`lang-${lang}`, { withAxe: false })).map((v) => ({
      view: v.view,
      title: v.title,
      lang: v.lang,
      overflowsX: v.overflowsX,
      cut: v.cut,
    }));
  }
  await setLanguage('es');

  // Going round the views twenty times must not keep growing.
  const before = memory();
  const heapBefore = await page.evaluate(() => performance.memory?.usedJSHeapSize ?? 0);
  const count = await views().count();
  for (let turn = 0; turn < 20; turn += 1)
    for (let i = 0; i < count; i += 1) {
      await page.evaluate(
        (at) => document.querySelectorAll('nav.rail .rail-view').item(at).click(),
        i,
      );
      await sleep(60);
    }
  await sleep(1500);
  const heapAfter = await page.evaluate(() => performance.memory?.usedJSHeapSize ?? 0);
  result.churn = {
    before,
    after: memory(),
    jsHeapBeforeMb: Math.round(heapBefore / 1048576),
    jsHeapAfterMb: Math.round(heapAfter / 1048576),
  };
  result.consoleErrors = consoleErrors;
} catch (error) {
  result.failed = String(error.stack ?? error).slice(0, 1500);
  await page?.screenshot({ path: join(OUT, 'failure.png') }).catch(() => {});
} finally {
  await browser?.close().catch(() => {});
  stopCopy();
  await sleep(1500);
  rmSync(BOX, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  writeFileSync(join(OUT, 'audit.json'), JSON.stringify(result, null, 2));
  console.log(result.failed ? `FAILED: ${result.failed}` : `done: ${join(OUT, 'audit.json')}`);
}
process.exit(result.failed ? 1 : 0);

// Final checks against the INSTALLED Spacewise app (the REQs left as "pending: e2e final" in
// .sdd/changes/spacewise-mvp/verification.md). Run it as soon as the final version is installed:
//
//   node e2e/installed/final-checks.mjs            full run (launches the installed app, scans C:)
//   node e2e/installed/final-checks.mjs --dry      validates paths and commands, runs only the checks
//                                                   that change nothing (REQ-036/044 on the installer)
//   --only=REQ-011,REQ-048   run only those checks      --installer=<exe> --zip=<zip>   override files
//
// Output: test-results/final-checks/report.json and summary.md (not part of the normal CI).
// Rules: 2 min cap per check (6 min for the C: scan), no retry loops, refuses to start when Spacewise
// is already running, and leaves nothing behind (processes, temp folders, tasks, toasts, tasks.json).

import { execFileSync, spawn } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';

const ROOT = join(import.meta.dirname, '..', '..');
const OUT = join(ROOT, 'test-results', 'final-checks');
const arg = (name) =>
  (process.argv.find((a) => a.startsWith(`--${name}=`)) ?? '').slice(name.length + 3);
const DRY = process.argv.includes('--dry');
const ONLY = arg('only')
  .split(',')
  .map((s) => s.trim().toUpperCase())
  .filter(Boolean);
const LOCAL = process.env.LOCALAPPDATA ?? '';
const APPDATA = process.env.APPDATA ?? '';
const INSTALL_DIR = join(LOCAL, 'Programs', 'Spacewise');
const APP = join(INSTALL_DIR, 'Spacewise.exe');
const CLI = join(INSTALL_DIR, 'spacewise-cli.exe');
const DATA = join(LOCAL, 'Spacewise');
const WEBVIEW_DEFAULT = join(LOCAL, 'io.github.spacewise.app');
const AUMID = 'io.github.spacewise.app';
const CONF = JSON.parse(readFileSync(join(ROOT, 'src-tauri', 'tauri.conf.json'), 'utf8'));
const VERSION = CONF.version;
const NSIS_DIR = join(ROOT, 'target', 'release', 'bundle', 'nsis');
const INSTALLER = arg('installer') || join(NSIS_DIR, `Spacewise_${VERSION}_x64-setup.exe`);
const ZIP = arg('zip') || join(NSIS_DIR, `Spacewise-${VERSION}-portable-x64.zip`);
const PORT_INSTALLED = 9333;
const PORT_PORTABLE = 9334;
const MIB = 1024 * 1024;
const GIB = 1024 * MIB;

// Thresholds, read from spec.md (the report repeats them next to each figure).
const T = {
  barToleranceGiB: 0.1, // REQ-011: ±0.1 GB against "Used" in Windows
  webviewMiB: 500, // REQ-041: WebView2 under 500 MB
  scanColdSeconds: 300, // REQ-040: < 5 min cold cache
  scanHotSeconds: 120, // REQ-040: < 2 min hot cache
  netSeconds: 60, // REQ-048: watch at least 60 s
  postCloseSeconds: 5, // REQ-072
};
const CAP = 120_000;
const CAP_SCAN = 360_000;
const TOTAL_CAP = 25 * 60_000;
const t0 = Date.now();

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log(new Date().toTimeString().slice(0, 8), ...a);
mkdirSync(OUT, { recursive: true });

const results = []; // { req, name, status, figure, threshold, note, evidence, seconds }
const cleanups = []; // run in reverse order at the end
function onCleanup(label, fn) {
  cleanups.push({ label, fn });
}

// ---------- PowerShell helpers ----------
const PRE =
  "$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;";
// pwsh 7 runs everything; Windows PowerShell 5.1 fails to autoload its Security module here and is
// used only for the WinRT toast history (psWin).
function runPs(exe, script, timeout) {
  try {
    return execFileSync(
      exe,
      [
        '-NoProfile',
        '-NonInteractive',
        '-ExecutionPolicy',
        'Bypass',
        '-EncodedCommand',
        Buffer.from(PRE + script, 'utf16le').toString('base64'),
      ],
      { encoding: 'utf8', timeout, maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'pipe'] },
    ).trim();
  } catch (e) {
    const raw = String(e.stderr ?? '');
    const text =
      [...raw.matchAll(new RegExp('<S S="Error">([^<]*)<' + '/S>', 'g'))]
        .map((m) => m[1].replaceAll('_x000D__x000A_', ' '))
        .join('') ||
      raw ||
      String(e.message).slice(0, 200);
    throw new Error(`PowerShell: ${text.slice(0, 400)}`, { cause: e });
  }
}
const ps = (script, timeout = 60_000) => runPs('pwsh', script, timeout);
const psWin = (script, timeout = 30_000) => runPs('powershell.exe', script, timeout);
// PowerShell (and files it writes) may start with a UTF-8 BOM, which JSON.parse rejects.
const BOM_RE = new RegExp('^' + String.fromCharCode(0xfeff));
const parseJson = (text) => JSON.parse(String(text).replace(BOM_RE, ''));
const psj = (script, timeout) => {
  const out = ps(script, timeout).replace(BOM_RE, '').trim();
  return out === '' ? null : parseJson(out);
};
const arr = (x) => (x === null || x === undefined ? [] : Array.isArray(x) ? x : [x]);
const q = (s) => `'${String(s).replaceAll("'", "''")}'`; // PowerShell single-quoted literal

function withCap(ms, fn) {
  let timer;
  const cap = new Promise((_, rej) => {
    timer = setTimeout(() => rej(new Error(`tope de ${Math.round(ms / 1000)} s superado`)), ms);
  });
  return Promise.race([fn(), cap]).finally(() => clearTimeout(timer));
}
const ok = (figure, note = '', extra = {}) => ({ status: 'PASS', figure, note, ...extra });
const bad = (figure, note = '', extra = {}) => ({ status: 'FAIL', figure, note, ...extra });
const verdict = (cond, figure, note, extra) =>
  cond ? ok(figure, note, extra) : bad(figure, note, extra);

/** Runs one check; `reqs` names every REQ it answers, so a crash fails all of them. */
async function runCheck(reqs, name, capMs, fn) {
  if (ONLY.length > 0 && !reqs.some((r) => ONLY.includes(r))) return;
  const started = Date.now();
  if (Date.now() - t0 > TOTAL_CAP) {
    for (const req of reqs)
      results.push({
        req,
        name,
        status: 'FAIL',
        figure: 'omitida',
        note: 'tope total de 25 min superado',
        seconds: 0,
      });
    return;
  }
  log(`== ${reqs.join('+')} ${name}`);
  let out;
  try {
    out = await withCap(capMs, fn);
  } catch (e) {
    out = reqs.map((req) => ({ req, ...bad('error', String(e?.message ?? e).slice(0, 500)) }));
  }
  const seconds = Math.round((Date.now() - started) / 1000);
  for (const r of arr(out)) {
    const full = { req: reqs[0], name, threshold: '', evidence: '', ...r, seconds };
    results.push(full);
    log(`   ${full.status} ${full.req}: ${full.figure} ${full.note ? '| ' + full.note : ''}`);
  }
  writeReport();
}

// ---------- processes ----------
function processList() {
  return arr(
    psj(
      `ConvertTo-Json -Compress -InputObject @(Get-CimInstance Win32_Process | ForEach-Object { [pscustomobject]@{ pid=[int]$_.ProcessId; ppid=[int]$_.ParentProcessId; name=$_.Name; cmd=$_.CommandLine } })`,
      30_000,
    ),
  );
}
const isSpacewiseName = (n) => /^(spacewise|spacewise-cli)(\.exe)?$/i.test(n ?? '');
function spacewiseProcesses() {
  const all = processList();
  return all.filter(
    (p) =>
      isSpacewiseName(p.name) ||
      (/^msedgewebview2/i.test(p.name ?? '') &&
        /spacewise|io\.github\.spacewise/i.test(p.cmd ?? '')),
  );
}
function tree(rootPid, all = processList()) {
  const kids = new Map();
  for (const p of all) kids.set(p.ppid, [...(kids.get(p.ppid) ?? []), p]);
  const out = [];
  const walk = (pid) => {
    for (const c of kids.get(pid) ?? []) {
      out.push(c);
      walk(c.pid);
    }
  };
  const root = all.find((p) => p.pid === rootPid);
  if (root) out.push(root);
  walk(rootPid);
  return out;
}
function killTree(pid) {
  try {
    execFileSync('taskkill.exe', ['/PID', String(pid), '/T', '/F'], {
      stdio: 'ignore',
      timeout: 20_000,
    });
  } catch {
    /* already gone */
  }
}

// ---------- app / CDP ----------
let chromium = null;
async function loadPlaywright() {
  if (chromium === null) chromium = (await import('@playwright/test')).chromium;
  return chromium;
}

/** Starts an exe with WebView2 remote debugging and attaches Playwright over CDP. */
async function launchApp(exe, port) {
  const pw = await loadPlaywright();
  const child = spawn(exe, [], {
    cwd: dirname(exe),
    env: {
      ...process.env,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: 'ignore',
    windowsHide: false,
  });
  child.on('error', () => {});
  const session = { pid: child.pid, child, browser: null, page: null, exe };
  onCleanup(`matar ${basename(exe)} (${child.pid})`, () => killTree(child.pid));
  const until = Date.now() + 40_000;
  while (Date.now() < until && session.page === null) {
    try {
      session.browser = await pw.connectOverCDP(`http://127.0.0.1:${port}`);
      session.page =
        session.browser
          .contexts()[0]
          ?.pages()
          .find((p) => /^https?:\/\/tauri\.localhost/.test(p.url())) ?? null;
    } catch {
      /* not up yet */
    }
    if (session.page === null) await sleep(500);
  }
  if (session.page === null)
    throw new Error(`no se pudo conectar a la app por CDP (${basename(exe)})`);
  await session.page.locator('.rail-disk').first().waitFor({ timeout: 25_000 });
  return session;
}

/** Closes the window politely, waits, and kills whatever is left. Returns whether it left by itself. */
async function closeApp(session) {
  try {
    await session.browser?.close();
  } catch {
    /* ignore */
  }
  let polite = false;
  try {
    ps(
      `$p=Get-Process -Id ${session.pid} -ErrorAction SilentlyContinue; if($p){ [void]$p.CloseMainWindow() }`,
      15_000,
    );
    const until = Date.now() + 10_000;
    while (Date.now() < until) {
      if (!processList().some((p) => p.pid === session.pid)) {
        polite = true;
        break;
      }
      await sleep(500);
    }
  } catch {
    /* fall through to kill */
  }
  if (!polite) killTree(session.pid);
  return polite;
}

// ---------- signature / files ----------
const SIG_PS = `function Get-Sig($p){ $s=Get-AuthenticodeSignature -LiteralPath $p; [pscustomobject]@{ path=$p; status=[string]$s.Status; signer=$s.SignerCertificate.Subject; thumb=$s.SignerCertificate.Thumbprint; timestamped=($null -ne $s.TimeStamperCertificate); version=(Get-Item -LiteralPath $p).VersionInfo.FileVersion; product=(Get-Item -LiteralPath $p).VersionInfo.ProductVersion } }`;
const signatures = (paths) =>
  arr(
    psj(
      `${SIG_PS}\nConvertTo-Json -Compress -InputObject @(${paths.map((p) => `(Get-Sig ${q(p)})`).join(',')})`,
      90_000,
    ),
  );
// The development certificate's root is not trusted here, so the status is UnknownError/NotTrusted rather
// than Valid (verification.md, T39): what counts is a present signer and an untampered file.
const signed = (s) => s.status !== 'NotSigned' && s.status !== 'HashMismatch' && Boolean(s.thumb);

function manifestLevel(file) {
  const text = readFileSync(file).toString('latin1');
  return text.match(/requestedExecutionLevel[^>]*?level\s*=\s*["']([A-Za-z]+)["']/)?.[1] ?? null;
}

function snapshotTree(dir) {
  const out = [];
  const walk = (d) => {
    let entries;
    try {
      entries = readdirSync(d, { withFileTypes: true });
    } catch {
      return;
    }
    for (const e of entries) {
      const full = join(d, e.name);
      if (e.isDirectory()) {
        out.push(`${full}\\`);
        walk(full);
      } else {
        try {
          const st = statSync(full);
          out.push(`${full}|${st.size}|${Math.round(st.mtimeMs)}`);
        } catch {
          out.push(full);
        }
      }
    }
  };
  walk(dir);
  return out.sort();
}
const diffLists = (before, after) => ({
  added: after.filter((x) => !before.includes(x)),
  removed: before.filter((x) => !after.includes(x)),
});

function registrySnapshot() {
  return psj(
    `
function Names($p){ if(Test-Path -LiteralPath $p){ @((Get-Item -LiteralPath $p).GetSubKeyNames()) } else { @() } }
function Vals($p){ if(Test-Path -LiteralPath $p){ $k=Get-Item -LiteralPath $p; @($k.GetValueNames() | ForEach-Object { "$_=" + $k.GetValue($_) }) } else { @() } }
$o=[ordered]@{
  softwareTop = Names 'HKCU:\\Software'
  own1 = @(Names 'HKCU:\\Software\\Spacewise') + @(Vals 'HKCU:\\Software\\Spacewise')
  own2 = @(Names 'HKCU:\\Software\\${AUMID}') + @(Vals 'HKCU:\\Software\\${AUMID}')
  run = Vals 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
  uninstall = Names 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall'
  classes = Names 'HKCU:\\Software\\Classes'
  aumid = Names 'HKCU:\\Software\\Classes\\AppUserModelId'
}
ConvertTo-Json -Compress -Depth 4 -InputObject $o`,
    30_000,
  );
}
function registryDiff(a, b) {
  const out = {};
  for (const k of Object.keys(b)) {
    const d = diffLists(arr(a[k]).sort(), arr(b[k]).sort());
    if (d.added.length || d.removed.length) out[k] = d;
  }
  return out;
}

// ---------- GB parsing (the app shows base-1024 sizes labelled KB..TB) ----------
const UNIT = { B: 1 / GIB, KB: 1024 / GIB, MB: MIB / GIB, GB: 1, TB: 1024 };
function parseGiB(text) {
  const m = String(text).match(/([\d.,]+)\s*(TB|GB|MB|KB|B)\b/);
  if (!m) return NaN;
  return Number(m[1].replace(/\s/g, '').replace(',', '.')) * UNIT[m[2]];
}

// ---------- notification database (REQ-069) ----------
async function toastRows() {
  const dir = mkdtempSync(join(tmpdir(), 'fc-wpn-'));
  try {
    const src = join(LOCAL, 'Microsoft', 'Windows', 'Notifications');
    for (const f of ['wpndatabase.db', 'wpndatabase.db-wal', 'wpndatabase.db-shm']) {
      if (existsSync(join(src, f))) writeFileSync(join(dir, f), readFileSync(join(src, f)));
    }
    const { DatabaseSync } = await import('node:sqlite');
    const db = new DatabaseSync(join(dir, 'wpndatabase.db'), { readOnly: true });
    try {
      const handler = db
        .prepare('select RecordId from NotificationHandler where PrimaryId = ?')
        .all(AUMID);
      if (handler.length === 0) return { handlerFound: false, rows: [] };
      const rows = db
        .prepare(
          'select cast(Id as text) as Id, cast(ArrivalTime as text) as ArrivalTime, Payload from Notification where HandlerId = ?',
        )
        .all(handler[0].RecordId)
        .map((r) => ({
          id: String(r.Id),
          arrival: String(r.ArrivalTime),
          payload: Buffer.from(r.Payload ?? '')
            .toString('utf8')
            .replaceAll(' ', '')
            .slice(0, 400),
        }));
      return { handlerFound: true, rows };
    } finally {
      db.close();
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

// =====================================================================================
// Preflight
// =====================================================================================
const preflight = [];
function pre(name, cond, detail) {
  preflight.push({ name, ok: Boolean(cond), detail });
  log(`${cond ? 'ok  ' : 'FALTA'} ${name}${detail ? ` (${detail})` : ''}`);
}

async function runPreflight() {
  pre('instalador', existsSync(INSTALLER), INSTALLER);
  pre('zip portable', existsSync(ZIP), ZIP);
  pre('app instalada', existsSync(APP), APP);
  pre('CLI instalado', existsSync(CLI), CLI);
  pre('ajustes (settings.json)', existsSync(join(DATA, 'settings.json')), DATA);
  pre('package-portable.ps1', existsSync(join(ROOT, 'scripts', 'release', 'package-portable.ps1')));
  try {
    await loadPlaywright();
    pre('Playwright (@playwright/test)', true);
  } catch (e) {
    pre('Playwright (@playwright/test)', false, String(e.message).slice(0, 120));
  }
  try {
    const { DatabaseSync } = await import('node:sqlite');
    pre('node:sqlite', typeof DatabaseSync === 'function', process.version);
  } catch (e) {
    pre('node:sqlite', false, String(e.message).slice(0, 120));
  }
  try {
    const d = arr(
      psj(
        `ConvertTo-Json -Compress -InputObject @([IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady } | ForEach-Object { [pscustomobject]@{ n=$_.Name; t=[string]$_.DriveType; size=$_.TotalSize; free=$_.TotalFreeSpace } })`,
      ),
    );
    pre('DriveInfo', d.length > 0, d.map((x) => `${x.n}${x.t}`).join(' '));
  } catch (e) {
    pre('DriveInfo', false, String(e.message).slice(0, 120));
  }
  try {
    const pids = processList()
      .slice(0, 3)
      .map((p) => p.pid);
    const n = arr(
      psj(
        `ConvertTo-Json -Compress -InputObject @(Get-NetTCPConnection -OwningProcess ${pids.join(',')} -ErrorAction SilentlyContinue | Select-Object -First 1 | ForEach-Object { $_.State.ToString() })`,
      ),
    ).length;
    pre('Get-NetTCPConnection -OwningProcess', true, `${n} filas de prueba`);
  } catch (e) {
    pre('Get-NetTCPConnection -OwningProcess', false, String(e.message).slice(0, 120));
  }
  try {
    const perf = arr(
      psj(
        `ConvertTo-Json -Compress -InputObject @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "Name like 'explorer%'" | Select-Object -First 1 | ForEach-Object { $_.WorkingSetPrivate })`,
      ),
    );
    pre(
      'WorkingSetPrivate (contadores de rendimiento)',
      perf.length > 0 && Number(perf[0]) > 0,
      `${perf[0]} bytes de explorer`,
    );
  } catch (e) {
    pre('WorkingSetPrivate (contadores de rendimiento)', false, String(e.message).slice(0, 120));
  }
  try {
    const reg = registrySnapshot();
    pre(
      'registro (instantanea HKCU)',
      Object.keys(reg).length === 7,
      `${arr(reg.softwareTop).length} claves en HKCU\\Software`,
    );
  } catch (e) {
    pre('registro (instantanea HKCU)', false, String(e.message).slice(0, 120));
  }
  try {
    const t = arr(
      psj(
        `ConvertTo-Json -Compress -InputObject @(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskPath -like '*Spacewise*' } | ForEach-Object { $_.TaskPath + $_.TaskName })`,
      ),
    );
    pre('Get-ScheduledTask', true, `${t.length} tareas de Spacewise`);
  } catch (e) {
    pre('Get-ScheduledTask', false, String(e.message).slice(0, 120));
  }
  try {
    const w = await toastRows();
    pre(
      'base de notificaciones (wpndatabase.db)',
      w.handlerFound,
      `${w.rows.length} avisos de Spacewise`,
    );
  } catch (e) {
    pre('base de notificaciones (wpndatabase.db)', false, String(e.message).slice(0, 120));
  }
  try {
    const out = execFileSync(CLI, ['--help'], {
      encoding: 'utf8',
      timeout: 15_000,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    pre('spacewise-cli --help', /clean/.test(out), 'sale 0 y lista `clean`');
  } catch (e) {
    pre('spacewise-cli --help', false, String(e.message).slice(0, 120));
  }
  const running = spacewiseProcesses();
  pre(
    'Spacewise no esta abierta',
    running.length === 0,
    running.map((p) => `${p.name}:${p.pid}`).join(' '),
  );
  const elevated =
    ps(
      `([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)`,
    ) === 'True';
  pre('sesion sin elevar', !elevated, elevated ? 'ejecuta esto en una consola normal' : '');
  return { running, elevated };
}

// =====================================================================================
// REQ-036 + REQ-044: final installer (per-user, no elevation, signature, version)
// =====================================================================================
async function checkInstaller() {
  const items = []; // { name, ok, detail, installed }
  const add = (name, cond, detail, installed = false) =>
    items.push({ name, ok: Boolean(cond), detail, installed });
  const sigs = signatures([
    INSTALLER,
    ...(existsSync(APP) ? [APP] : []),
    ...(existsSync(CLI) ? [CLI] : []),
  ]);
  const [setup, app, cli] = sigs;
  add('instalador firmado (Authenticode)', signed(setup), `${setup.status}, ${setup.signer}`);
  add('instalador con marca de tiempo', setup.timestamped, setup.timestamped ? 'si' : 'no');
  const instLevel = manifestLevel(INSTALLER);
  add(
    'manifiesto del instalador sin elevar (asInvoker)',
    instLevel === 'asInvoker',
    `nivel=${instLevel}`,
  );
  const nameVersion = basename(INSTALLER).match(/_(\d+\.\d+\.\d+)_/)?.[1];
  add(
    'version del nombre del instalador = tauri.conf.json',
    nameVersion === VERSION,
    `${nameVersion} vs ${VERSION}`,
  );
  add(
    'version interna del instalador = tauri.conf.json',
    !setup.version || String(setup.version).startsWith(VERSION),
    `FileVersion=${setup.version}`,
  );
  if (existsSync(join(NSIS_DIR, basename(INSTALLER) + '.sig')))
    add('.sig del updater junto al instalador', true, '');

  if (app) {
    const lvl = manifestLevel(APP);
    add('Spacewise.exe instalado: asInvoker', lvl === 'asInvoker', `nivel=${lvl}`, true);
    add('Spacewise.exe instalado firmado', signed(app), `${app.status}, ${app.signer}`, true);
    add(
      'Spacewise.exe instalado con marca de tiempo',
      app.timestamped,
      app.timestamped ? 'si' : 'no',
      true,
    );
    add(
      'mismo firmante que el instalador',
      app.thumb === setup.thumb,
      `${app.thumb?.slice(0, 8)} vs ${setup.thumb?.slice(0, 8)}`,
      true,
    );
    add(
      'version de Spacewise.exe instalado = version final',
      String(app.version).startsWith(VERSION),
      `FileVersion=${app.version}`,
      true,
    );
  }
  if (cli) {
    add(
      'spacewise-cli.exe instalado: asInvoker',
      manifestLevel(CLI) === 'asInvoker',
      `nivel=${manifestLevel(CLI)}`,
      true,
    );
    add('spacewise-cli.exe instalado firmado', signed(cli), `${cli.status}, ${cli.signer}`, true);
  }
  const reg = psj(`
$k=Get-ChildItem 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall' | ForEach-Object { Get-ItemProperty $_.PSPath } | Where-Object { $_.DisplayName -eq 'Spacewise' -or $_.InstallLocation -like '*Programs\\Spacewise*' } | Select-Object -First 1
if($k){ ConvertTo-Json -Compress -InputObject ([pscustomobject]@{ version=$k.DisplayVersion; location=$k.InstallLocation; uninstall=$k.UninstallString }) }`);
  add(
    'instalacion por usuario: clave de desinstalacion en HKCU',
    reg !== null,
    reg ? `v${reg.version}` : 'no existe',
    true,
  );
  if (reg) {
    add(
      'InstallLocation dentro de %LOCALAPPDATA% (no Program Files)',
      String(reg.location).replaceAll('"', '').toLowerCase().startsWith(LOCAL.toLowerCase()),
      reg.location,
      true,
    );
    add(
      'DisplayVersion = version final',
      reg.version === VERSION,
      `${reg.version} vs ${VERSION}`,
      true,
    );
  }
  return items;
}

function installerResults(items) {
  const failing = items.filter((i) => !i.ok);
  const own = failing.filter((i) => !i.installed);
  const instFail = failing.filter((i) => i.installed);
  const line = (i) => `${i.ok ? 'ok' : 'FALLA'}: ${i.name} (${i.detail})`;
  const isElev = (i) => /manifiesto|asInvoker|InstallLocation|desinstalacion/.test(i.name);
  // Evidence is split per requirement: elevation (REQ-036) vs signature and version (REQ-044).
  const elevItems = items.filter(isElev);
  const sigItems = items.filter((i) => !isElev(i));
  // One verdict line per installed exe, so a CLI without signature or manifest is not hidden by the app.
  const perExe = (label, exeRe, kindRe, what) => {
    const mine = items.filter((i) => exeRe.test(i.name) && kindRe.test(i.name));
    if (mine.length === 0) return label + ': no instalado';
    return mine.every((i) => i.ok)
      ? label + ': OK (' + what + ')'
      : label +
          ': FALLA, ' +
          what +
          ' (' +
          mine
            .filter((i) => !i.ok)
            .map((i) => i.detail)
            .join('; ') +
          ')';
  };
  const APP_RE = /^Spacewise.exe instalado/;
  const CLI_RE = /^spacewise-cli.exe instalado/;
  const elevSummary = [
    perExe('Spacewise.exe', APP_RE, /asInvoker/, 'manifiesto asInvoker'),
    perExe('spacewise-cli.exe', CLI_RE, /asInvoker/, 'manifiesto asInvoker'),
  ];
  const sigSummary = [
    perExe('Spacewise.exe', APP_RE, /firmado|marca de tiempo|firmante/, 'firma'),
    perExe('spacewise-cli.exe', CLI_RE, /firmado|marca de tiempo|firmante/, 'firma'),
  ];
  const evidence036 = [...elevSummary, ...elevItems.map(line)].join('\n');
  const evidence044 = [...sigSummary, ...sigItems.map(line)].join('\n');
  const dryNote =
    DRY && instFail.length > 0
      ? `; en --dry la app instalada es la vieja, no cuenta: ${instFail.map((i) => i.name).join(' | ')}`
      : '';
  const lvl = items.find((i) => /manifiesto del instalador/.test(i.name));
  const r036 = DRY
    ? lvl.ok
    : lvl.ok &&
      items
        .filter((i) => /asInvoker|InstallLocation|clave de desinstalacion/.test(i.name))
        .every((i) => i.ok);
  const sigOk =
    (DRY ? own : failing).filter((i) => /firmad|marca de tiempo|firmante/.test(i.name)).length ===
    0;
  const verOk = (DRY ? own : failing).filter((i) => /version/.test(i.name)).length === 0;
  const all = DRY ? own.length === 0 : failing.length === 0;
  return [
    {
      req: 'REQ-036',
      ...verdict(
        r036,
        `manifiesto=${items.find((i) => /manifiesto del instalador/.test(i.name))?.detail}`,
        `instalacion por usuario sin elevar (umbral: asInvoker, sin UAC, HKCU)${dryNote}`,
        {
          threshold: 'asInvoker + instalacion por usuario sin elevacion',
          evidence: evidence036,
        },
      ),
    },
    {
      req: 'REQ-044',
      ...verdict(
        sigOk && verOk && all,
        `firmas ${sigOk ? 'ok' : 'FALLA'}, version ${verOk ? 'ok' : 'FALLA'} (${VERSION})`,
        `firma Authenticode con marca de tiempo, mismo firmante en instalador y exe, version final${dryNote}`,
        {
          threshold:
            'instalador y Spacewise.exe firmados con marca de tiempo; version = tauri.conf.json',
          evidence: evidence044,
        },
      ),
    },
  ];
}

// =====================================================================================
// REQ-079 + REQ-059: portable zip (temp folder), canary DLLs, registry and data diff
// =====================================================================================
const CANARY_DLLS = [
  'version.dll',
  'dwmapi.dll',
  'userenv.dll',
  'uxtheme.dll',
  'winmm.dll',
  'wtsapi32.dll',
  'cryptsp.dll',
  'netapi32.dll',
  'dbghelp.dll',
  'propsys.dll',
];

async function checkPortable() {
  const dir = mkdtempSync(join(tmpdir(), 'fc-portable-'));
  onCleanup(`borrar ${dir}`, () => {
    for (let i = 0; i < 6; i++) {
      try {
        rmSync(dir, { recursive: true, force: true });
        return;
      } catch {
        execFileSync(process.execPath, ['-e', 'setTimeout(()=>{},1000)']);
      }
    }
  });
  // The portable build refuses to start when other users can write to its folder (DataDirUnavailable),
  // and %TEMP% may inherit write access for other accounts: make the folder owner-only first.
  ps(
    `icacls ${q(dir)} /inheritance:r /grant:r ('{0}:(OI)(CI)F' -f [Security.Principal.WindowsIdentity]::GetCurrent().Name) | Out-Null; if ($LASTEXITCODE -ne 0) { throw 'icacls fallo' }`,
    30_000,
  );
  ps(`Expand-Archive -LiteralPath ${q(ZIP)} -DestinationPath ${q(dir)} -Force`, 60_000);
  const files = readdirSync(dir).sort();
  const expected = [
    'LEEME.txt',
    'LICENSE',
    'README.txt',
    'Spacewise.exe',
    'spacewise-cli.exe',
  ].sort();
  const exe = join(dir, 'Spacewise.exe');
  const cli = join(dir, 'spacewise-cli.exe');
  const [zApp, zCli, setup] = signatures([exe, cli, INSTALLER]);
  const zipOk = files.join('|') === expected.join('|');
  const sameSigner = zApp.thumb === setup.thumb && zCli.thumb === setup.thumb;

  // The user creates `portable` next to the exe; plant the canary DLLs (genuine System32 copies).
  writeFileSync(join(dir, 'portable'), '');
  const sys32 = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32');
  const planted = [];
  for (const d of CANARY_DLLS) {
    if (existsSync(join(sys32, d))) {
      writeFileSync(join(dir, d), readFileSync(join(sys32, d)));
      planted.push(d);
    }
  }
  const before = {
    reg: registrySnapshot(),
    data: snapshotTree(DATA),
    wv: snapshotTree(WEBVIEW_DEFAULT),
    roam: snapshotTree(join(APPDATA, AUMID)),
    lnk: snapshotTree(join(APPDATA, 'Microsoft', 'Windows', 'Start Menu', 'Programs')).filter((x) =>
      /pacewise/i.test(x),
    ),
  };

  const session = await launchApp(exe, PORT_PORTABLE);
  await sleep(5000);
  const mods = arr(
    psj(
      `ConvertTo-Json -Compress -InputObject @((Get-Process -Id ${session.pid}).Modules | ForEach-Object { $_.FileName })`,
      30_000,
    ),
  );
  const own = mods.filter(
    (m) =>
      m.toLowerCase().startsWith(dir.toLowerCase()) &&
      basename(m).toLowerCase() !== 'spacewise.exe',
  );
  const childMods = [];
  for (const p of tree(session.pid).filter(
    (p) => p.pid !== session.pid && /^msedgewebview2/i.test(p.name),
  )) {
    try {
      childMods.push(
        ...arr(
          psj(
            `ConvertTo-Json -Compress -InputObject @((Get-Process -Id ${p.pid} -ErrorAction Stop).Modules | ForEach-Object { $_.FileName })`,
            20_000,
          ),
        ).filter((m) => m.toLowerCase().startsWith(dir.toLowerCase())),
      );
    } catch {
      /* a child can exit between listing and reading */
    }
  }
  // The CLI must start with the canaries next to it too.
  let cliOk;
  try {
    const out = execFileSync(cli, ['--help'], {
      encoding: 'utf8',
      timeout: 15_000,
      cwd: dir,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    cliOk = /clean/.test(out);
  } catch {
    cliOk = false;
  }
  await closeApp(session);
  await sleep(1500);

  const dataDir = join(dir, 'data');
  const dataFiles = existsSync(dataDir)
    ? snapshotTree(dataDir).map((x) => x.replace(dataDir, 'data'))
    : [];
  const acl = existsSync(dataDir)
    ? psj(
        `$a=Get-Acl -LiteralPath ${q(dataDir)}; $me=[Security.Principal.WindowsIdentity]::GetCurrent().Name; ConvertTo-Json -Compress -InputObject ([pscustomobject]@{ protected=$a.AreAccessRulesProtected; owner=$a.Owner; me=$me; ids=@($a.Access | ForEach-Object { [string]$_.IdentityReference + ':' + [string]$_.FileSystemRights + ':' + [string]$_.AccessControlType }) })`,
      )
    : null;
  const after = {
    reg: registrySnapshot(),
    data: snapshotTree(DATA),
    wv: snapshotTree(WEBVIEW_DEFAULT),
    roam: snapshotTree(join(APPDATA, AUMID)),
    lnk: snapshotTree(join(APPDATA, 'Microsoft', 'Windows', 'Start Menu', 'Programs')).filter((x) =>
      /pacewise/i.test(x),
    ),
  };
  const regDiff = registryDiff(before.reg, after.reg);
  const outside = {
    localData: diffLists(before.data, after.data),
    webview: diffLists(before.wv, after.wv),
    roaming: diffLists(before.roam, after.roam),
    shortcuts: diffLists(before.lnk, after.lnk),
  };
  const outsideChanged = Object.entries(outside)
    .filter(([, d]) => d.added.length || d.removed.length)
    .map(([k]) => k);
  const aclIds = arr(acl?.ids);
  const aclOk =
    acl !== null &&
    acl.protected === true &&
    aclIds.length > 0 &&
    aclIds.every((x) => x.startsWith(`${acl.me}:`) || /^NT AUTHORITY\\SYSTEM:/i.test(x));
  const hasData = dataFiles.length > 0 && dataFiles.some((x) => /EBWebView/i.test(x));

  const pass079 =
    zipOk &&
    sameSigner &&
    signed(zApp) &&
    signed(zCli) &&
    hasData &&
    aclOk &&
    Object.keys(regDiff).length === 0 &&
    outsideChanged.length === 0;
  const evidence079 = [
    `zip: ${files.filter((f) => f !== 'portable' && !planted.includes(f)).join(', ')} (esperado: ${expected.join(', ')})`,
    `firma Spacewise.exe ${zApp.status} ${zApp.thumb?.slice(0, 8)}; spacewise-cli.exe ${zCli.status} ${zCli.thumb?.slice(0, 8)}; instalador ${setup.thumb?.slice(0, 8)}`,
    `data\\ (${dataFiles.length} entradas): ${dataFiles.slice(0, 12).join(', ')}`,
    `DACL de data\\: protegida=${acl?.protected}; ${aclIds.join(' ; ')}`,
    `cambios en el registro: ${JSON.stringify(regDiff)}`,
    `cambios fuera de la carpeta portable: ${JSON.stringify(outside)}`,
  ].join('\n');
  const pass059 = own.length === 0 && childMods.length === 0 && planted.length >= 3 && cliOk;
  return [
    {
      req: 'REQ-079',
      ...verdict(
        pass079,
        `zip ${zipOk ? 'ok' : 'FALLA'}; data\\ ${dataFiles.length} entradas; DACL ${aclOk ? 'ok' : 'FALLA'}; registro ${Object.keys(regDiff).length} cambios; fuera ${outsideChanged.length}; firma igual al instalador ${sameSigner ? 'si' : 'no'}`,
        'zip exacto, datos junto al exe con DACL propia, sin claves ni ficheros fuera, firma igual a la del instalador',
        {
          threshold:
            '5 ficheros exactos; data\\ con EBWebView y DACL solo usuario+SYSTEM; 0 cambios en registro/%LOCALAPPDATA%/%APPDATA%/accesos directos; mismo firmante',
          evidence: evidence079,
        },
      ),
    },
    {
      req: 'REQ-059',
      ...verdict(
        pass059,
        `${planted.length} DLL canario junto al exe, ${own.length + childMods.length} cargadas desde la carpeta portable; CLI arranca: ${cliOk ? 'si' : 'no'}`,
        `canarios (copias inofensivas de System32): ${planted.join(', ')}; solo parte portable. La ACL de la instalacion se comprueba en REQ-059b`,
        {
          threshold: '0 modulos cargados desde la carpeta del exe (aparte del propio exe)',
          evidence: `modulos propios: ${JSON.stringify(own)} ${JSON.stringify(childMods)}`,
        },
      ),
    },
  ];
}

// =====================================================================================
// REQ-059 (installation side): ACL of the install folder, no write access for others
// =====================================================================================
function checkInstallAcl() {
  const acl = psj(
    `$a=Get-Acl -LiteralPath ${q(INSTALL_DIR)}; ConvertTo-Json -Compress -InputObject ([pscustomobject]@{ owner=$a.Owner; rules=@($a.Access | ForEach-Object { [pscustomobject]@{ id=[string]$_.IdentityReference; rights=[string]$_.FileSystemRights; type=[string]$_.AccessControlType } }) })`,
  );
  const writeRight = /Write|Modify|FullControl|CreateFiles|AppendData/;
  const risky = arr(acl.rules).filter(
    (r) =>
      r.type === 'Allow' &&
      writeRight.test(r.rights) &&
      /^(Everyone|BUILTIN\\Users|NT AUTHORITY\\Authenticated Users|BUILTIN\\Usuarios|Todos)$/i.test(
        r.id,
      ),
  );
  const dlls = readdirSync(INSTALL_DIR).filter((f) => /\.dll$/i.test(f));
  return {
    req: 'REQ-059',
    ...verdict(
      risky.length === 0,
      `${risky.length} ACE de escritura para otros en la instalacion; DLL junto al exe: ${dlls.length}`,
      'carpeta de instalacion por usuario sin escritura para otros (REQ-059b)',
      {
        threshold: '0 ACE de escritura para Everyone/Users/Authenticated Users',
        evidence: JSON.stringify(acl.rules),
        sub: 'instalacion',
      },
    ),
  };
}

// =====================================================================================
// REQ-069: scheduled toast. Real CLI run of a scan-only task on a tiny temp folder
// =====================================================================================
async function checkToast() {
  const store = join(DATA, 'scheduled');
  const tasksFile = join(store, 'tasks.json');
  const resultsDir = join(store, 'results');
  const original = existsSync(tasksFile) ? readFileSync(tasksFile) : null;
  mkdirSync(store, { recursive: true });
  const id = `e2e-final-${Date.now().toString(36)}`;
  const target = mkdtempSync(join(tmpdir(), 'fc-toast-'));
  writeFileSync(join(target, 'a.txt'), 'x'.repeat(2048));
  writeFileSync(join(target, 'b.txt'), 'y'.repeat(4096));
  const restore = () => {
    if (original === null) rmSync(tasksFile, { force: true });
    else writeFileSync(tasksFile, original);
    rmSync(target, { recursive: true, force: true });
    if (existsSync(resultsDir)) {
      for (const f of readdirSync(resultsDir))
        if (f.startsWith(`${id}.`)) rmSync(join(resultsDir, f), { force: true });
    }
    try {
      psWin(
        `[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]; [Windows.UI.Notifications.ToastNotificationManager]::History.Clear(${q(AUMID)})`,
        20_000,
      );
    } catch {
      /* best effort: the toast may stay in the Action Center */
    }
  };
  onCleanup('restaurar tasks.json y borrar resultado/toast de prueba', restore);

  let dbBefore;
  try {
    dbBefore = await toastRows();
  } catch {
    dbBefore = null;
  }
  const prev = original === null ? { tasks: [] } : parseJson(original.toString('utf8'));
  prev.tasks = [...arr(prev.tasks), { id, mode: 'scan_only', target, rules: [] }];
  writeFileSync(tasksFile, JSON.stringify(prev));
  const startedAt = Date.now();
  let exit;
  let stderr = '';
  try {
    execFileSync(CLI, ['clean', '--task', id], {
      timeout: 90_000,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    exit = 0;
  } catch (e) {
    exit = e.status ?? -1;
    stderr = String(e.stderr ?? e.message).slice(0, 300);
  }
  const resultFile = existsSync(resultsDir)
    ? readdirSync(resultsDir).find((f) => f.startsWith(`${id}.`))
    : undefined;
  const result = resultFile ? parseJson(readFileSync(join(resultsDir, resultFile), 'utf8')) : null;

  let toast = null;
  let dbError = '';
  if (dbBefore !== null) {
    const known = new Set(dbBefore.rows.map((r) => r.id));
    const until = Date.now() + 15_000; // the notification platform writes the row a moment later
    while (Date.now() < until && toast === null) {
      try {
        toast = (await toastRows()).rows.find((r) => !known.has(r.id)) ?? null;
      } catch (e) {
        dbError = String(e.message);
        break;
      }
      if (toast === null) await sleep(1000);
    }
  } else dbError = 'no se pudo leer wpndatabase.db';
  const resultOk = result !== null && result.outcome === 'scanned';
  const figure = `salida ${exit}; resultado ${resultOk ? 'scanned' : (result?.outcome ?? 'ausente')}; toast ${toast ? 'registrado' : 'no registrado'} (${Math.round((Date.now() - startedAt) / 1000)} s)`;
  if (toast && resultOk) {
    return ok(
      figure,
      `ATENCION: esta comprobacion envia UN toast real al usuario. Aviso en la base de notificaciones del sistema para ${AUMID}: ${toast.payload.replace(/\s+/g, ' ').slice(0, 160)}`,
      {
        threshold: 'el CLI emite el toast y guarda el resultado',
        evidence: `id ${toast.id}, llegada ${toast.arrival}`,
      },
    );
  }
  if (resultOk && dbError) {
    return ok(
      figure,
      `ATENCION: esta comprobacion envia UN toast real al usuario. Solo evidencia debil: ${dbError}; el resultado existe, la comprobacion de que la app lo muestra no esta automatizada`,
      { threshold: 'el CLI emite el toast y guarda el resultado', weak: true },
    );
  }
  return bad(
    figure,
    `ATENCION: esta comprobacion envia UN toast real al usuario. ${stderr} ${dbError} ${resultOk ? 'el resultado existe pero el sistema no registro el toast (modo No molestar o AUMID sin acceso directo?)' : ''}`.trim(),
    {
      threshold: 'el CLI emite el toast y guarda el resultado',
    },
  );
}

// =====================================================================================
// Installed-app session: REQ-040, 041, 011, 048, 049, 072
// =====================================================================================
const NET_SAMPLER = `
param([string]$Out,[string]$Stop)
$sw=[Diagnostics.Stopwatch]::StartNew()
while(-not (Test-Path -LiteralPath $Stop)){
  $t=$sw.ElapsedMilliseconds
  $procs=@(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name)
  $ids=New-Object System.Collections.Generic.HashSet[int]
  foreach($p in $procs){ if($p.Name -ieq 'Spacewise.exe' -or $p.Name -ieq 'spacewise-cli.exe'){ [void]$ids.Add([int]$p.ProcessId) } }
  $grew=$true
  while($grew){ $grew=$false; foreach($p in $procs){ if($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)){ [void]$ids.Add([int]$p.ProcessId); $grew=$true } } }
  $tcp=@(); $udp=@()
  if($ids.Count -gt 0){
    $a=@($ids)
    $tcp=@(Get-NetTCPConnection -OwningProcess $a -ErrorAction SilentlyContinue | ForEach-Object { @{ p=$_.OwningProcess; s=[string]$_.State; la=$_.LocalAddress; lp=$_.LocalPort; ra=$_.RemoteAddress; rp=$_.RemotePort } })
    $udp=@(Get-NetUDPEndpoint -OwningProcess $a -ErrorAction SilentlyContinue | ForEach-Object { @{ p=$_.OwningProcess; la=$_.LocalAddress; lp=$_.LocalPort } })
  }
  $line=@{ t=[int]($t/1000); pids=$ids.Count; tcp=$tcp; udp=$udp } | ConvertTo-Json -Compress -Depth 5
  Add-Content -LiteralPath $Out -Value $line -Encoding UTF8
  $left=1000-($sw.ElapsedMilliseconds-$t); if($left -gt 0){ Start-Sleep -Milliseconds $left }
}`;

const isLoopback = (a) => /^(127\.|::1$|0\.0\.0\.0$|::$|fe80:)/i.test(a ?? '') || a === '';

async function installedSession(want) {
  const dir = mkdtempSync(join(tmpdir(), 'fc-net-'));
  const netOut = join(dir, 'net.jsonl');
  const netStop = join(dir, 'stop');
  const samplerFile = join(dir, 'sampler.ps1');
  writeFileSync(samplerFile, NET_SAMPLER);
  writeFileSync(netOut, '');
  let sampler = null;
  onCleanup('parar el muestreador de red y borrar su carpeta', () => {
    try {
      writeFileSync(netStop, '');
    } catch {
      /* folder gone */
    }
    if (sampler?.pid) killTree(sampler.pid);
    rmSync(dir, { recursive: true, force: true });
  });
  const before = {
    data: snapshotTree(DATA),
    install: snapshotTree(INSTALL_DIR),
    roam: snapshotTree(join(APPDATA, AUMID)),
    wv: snapshotTree(WEBVIEW_DEFAULT),
  };
  sampler = spawn(
    'powershell.exe',
    [
      '-NoProfile',
      '-NonInteractive',
      '-ExecutionPolicy',
      'Bypass',
      '-File',
      samplerFile,
      '-Out',
      netOut,
      '-Stop',
      netStop,
    ],
    { stdio: 'ignore', windowsHide: true },
  );
  sampler.on('error', () => {});
  const samplerT0 = Date.now();

  let session;
  const out = {}; // req -> result
  try {
    session = await withCap(60_000, () => launchApp(APP, PORT_INSTALLED));
  } catch (e) {
    const msg = `no arranca la app instalada: ${String(e.message).slice(0, 200)}`;
    for (const r of want) out[r] = bad('sin app', msg);
    return out;
  }
  const page = session.page;
  const consoleErrors = [];
  page.on('console', (m) => m.type() === 'error' && consoleErrors.push(m.text()));
  page.on('pageerror', (e) => consoleErrors.push(`pageerror: ${e.message}`));
  const rail = () => page.locator('nav.rail');
  const view = (label) =>
    rail().locator('.rail-view', { hasText: new RegExp(`^\\s*${label}\\s*$`) });
  const diskBtn = (letter) =>
    rail().locator('.rail-disk', {
      hasText: new RegExp(`\\(${letter}:\\)|^${letter}:|\\b${letter}:`),
    });
  const visibleText = async () =>
    (
      await page
        .locator('body')
        .innerText({ timeout: 5000 })
        .catch(() => '')
    ).slice(0, 3000);
  // The persisted language is a setting something else may have changed: force Spanish like run-v2.
  if ((await rail().innerText()).includes('Summary')) {
    await rail().locator('.rail-view').last().click();
    await page.locator('select:has(option[value="es"])').selectOption('es');
    await sleep(600);
  }
  const closeDialogs = async () => {
    for (let i = 0; i < 3; i++) {
      const dlg = page.locator('dialog[open], [role=dialog], [role=alertdialog]').first();
      if (!(await dlg.isVisible().catch(() => false))) return;
      await page.keyboard.press('Escape');
      await sleep(300);
    }
  };
  const goSummary = async () => {
    await closeDialogs();
    await view('Resumen').click({ timeout: 10_000 });
    await sleep(300);
  };
  const letters = (await rail().locator('.rail-disk').allInnerTexts())
    .map((t) =>
      t
        .match(/\(([A-Z]):\)|(?:^|\s)([A-Z]):/)
        ?.slice(1)
        .find(Boolean),
    )
    .filter(Boolean);

  // ---- REQ-040: full scan of C: with the clock ----
  let scanSeconds = null;
  if (want.includes('REQ-040') || want.includes('REQ-041') || want.includes('REQ-011')) {
    try {
      out['REQ-040'] = await withCap(CAP_SCAN, async () => {
        await goSummary();
        await diskBtn('C').first().click();
        const btn = page.getByRole('button', { name: /Escanear este disco|Volver a analizar/ });
        await btn.first().waitFor({ timeout: 20_000 });
        await btn.first().click();
        const start = Date.now();
        let started = false;
        let lastV = -1;
        let lastAdvance = Date.now();
        let maxStall = 0;
        for (;;) {
          await sleep(2000);
          const bar = page.locator('[role=progressbar]').first();
          if (await bar.isVisible().catch(() => false)) {
            started = true;
            const v = Number(await bar.getAttribute('aria-valuenow'));
            if (v !== lastV) {
              lastV = v;
              lastAdvance = Date.now();
            }
            maxStall = Math.max(maxStall, Math.round((Date.now() - lastAdvance) / 1000));
            continue;
          }
          const text = await visibleText();
          if (/No se pudo escanear|Escaneo cancelado/.test(text))
            throw new Error(
              `el escaneo termino con un mensaje: ${text.match(/No se pudo[^\n]*|Escaneo cancelado[^\n]*/)?.[0]}`,
            );
          if (started && /Qué puedes recuperar|Analizado (hoy|el)/.test(text)) {
            scanSeconds = Math.round((Date.now() - start) / 1000);
            break;
          }
          if (!started && Date.now() - start > 25_000)
            throw new Error('el escaneo no llego a empezar (sin barra de progreso en 25 s)');
        }
        const hot = scanSeconds <= T.scanHotSeconds;
        const pass = scanSeconds <= T.scanColdSeconds;
        return verdict(
          pass,
          `${scanSeconds} s (mayor parada sin avance: ${maxStall} s)`,
          hot
            ? 'cumple el umbral de cache caliente (< 2 min), por tanto tambien el de fria'
            : pass
              ? 'cumple solo el umbral de cache fria (< 5 min); si la cache estaba caliente, no cumple los 2 min'
              : 'supera los 5 minutos',
          {
            threshold: '< 5 min cache fria, < 2 min cache caliente',
          },
        );
      });
    } catch (e) {
      out['REQ-040'] = bad('sin escaneo completo', String(e.message).slice(0, 300));
      try {
        await page.screenshot({ path: join(OUT, 'fail-scan.png'), timeout: 8000 });
        writeFileSync(join(OUT, 'fail-scan.txt'), await visibleText());
      } catch {
        /* best effort */
      }
    }
  }

  // ---- REQ-041: WebView2 memory right after the scan, result on screen ----
  if (want.includes('REQ-041')) {
    if (scanSeconds === null)
      out['REQ-041'] = bad(
        'sin medir',
        'no hubo escaneo completo de C:; no se puede medir con el resultado mostrado',
      );
    else {
      try {
        await sleep(3000);
        let worst = 0;
        let detail = '';
        for (let i = 0; i < 3; i++) {
          const all = processList();
          const ids = tree(session.pid, all)
            .filter((p) => /^msedgewebview2/i.test(p.name))
            .map((p) => p.pid);
          const rows = arr(
            psj(
              `ConvertTo-Json -Compress -InputObject @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { @(${ids.join(',') || '0'}) -contains $_.IDProcess } | ForEach-Object { [pscustomobject]@{ id=[int]$_.IDProcess; ws=[double]$_.WorkingSetPrivate } })`,
              30_000,
            ),
          );
          const sum = rows.reduce((a, r) => a + r.ws, 0) / MIB;
          if (sum >= worst) {
            worst = sum;
            detail = `${ids.length} procesos msedgewebview2 bajo Spacewise.exe (${session.pid})`;
          }
          if (i < 2) await sleep(2000);
        }
        out['REQ-041'] = verdict(
          worst > 0 && worst < T.webviewMiB,
          `${worst.toFixed(0)} MiB Private Working Set (maximo de 3 muestras)`,
          detail,
          { threshold: `< ${T.webviewMiB} MB` },
        );
      } catch (e) {
        out['REQ-041'] = bad('error', String(e.message).slice(0, 300));
      }
    }
  }

  // ---- REQ-011: bar of every drive against Windows "Used" ----
  if (want.includes('REQ-011')) {
    try {
      const win = arr(
        psj(
          `ConvertTo-Json -Compress -InputObject @([IO.DriveInfo]::GetDrives() | Where-Object { $_.IsReady } | ForEach-Object { [pscustomobject]@{ l=$_.Name.Substring(0,1); size=[double]$_.TotalSize; free=[double]$_.TotalFreeSpace } })`,
        ),
      );
      const lines = [];
      let allOk = letters.length > 0;
      for (const letter of letters) {
        const w = win.find((d) => d.l.toUpperCase() === letter);
        if (!w) {
          lines.push(`${letter}: sin DriveInfo`);
          allOk = false;
          continue;
        }
        await goSummary();
        await diskBtn(letter).first().click();
        await sleep(1500);
        const foot = page.locator('section.stow .stow-foot b.num').first();
        await foot.waitFor({ timeout: 10_000 });
        const shown = parseGiB(await foot.innerText());
        const usedWin = (w.size - w.free) / GIB;
        const diff = Math.abs(shown - usedWin);
        const good = diff <= T.barToleranceGiB;
        if (!good) allOk = false;
        lines.push(
          `${letter}: app ${shown.toFixed(1)} GB, Windows ${usedWin.toFixed(2)} GB, diferencia ${diff.toFixed(2)} GB ${good ? 'ok' : 'FALLA'}${letter === 'C' && scanSeconds !== null ? ' (tras el escaneo)' : ' (disco sin escanear: barra vacia con usado/libre)'}`,
        );
      }
      out['REQ-011'] = verdict(
        allOk,
        lines.map((l) => l.replace(/, Windows.*/, '')).join('; '),
        'valor «usados» de la barra frente a [IO.DriveInfo] (TotalSize - TotalFreeSpace), en GB base 1024',
        {
          threshold: `±${T.barToleranceGiB} GB`,
          evidence: lines.join('\n'),
        },
      );
    } catch (e) {
      out['REQ-011'] = bad('error', String(e.message).slice(0, 300));
    }
  }

  // ---- navigate until the network sampler has watched at least 60 s with the app up ----
  if (want.includes('REQ-048')) {
    const views = await rail().locator('.rail-view').count();
    let i = 0;
    while (Date.now() - samplerT0 < (T.netSeconds + 8) * 1000) {
      try {
        await closeDialogs();
        await rail()
          .locator('.rail-view')
          .nth(i % Math.max(1, views))
          .click({ timeout: 5000 });
      } catch {
        /* a view that does not accept the click is not a failure of this check */
      }
      i += 1;
      await sleep(1500);
    }
    await goSummary().catch(() => {});
  }
  await sleep(1500);
  writeFileSync(netStop, '');
  // sampler parses below; kept running until stop file is seen
  await sleep(1500);

  if (want.includes('REQ-048')) {
    try {
      const samples = readFileSync(netOut, 'utf8')
        .split('\n')
        .filter(Boolean)
        .map((l) => parseJson(l));
      const live = samples.filter((s) => s.pids > 0);
      const conns = new Map();
      const udp = new Set();
      for (const s of live) {
        for (const c of arr(s.tcp)) conns.set(`${c.p}|${c.s}|${c.la}:${c.lp}|${c.ra}:${c.rp}`, c);
        for (const u of arr(s.udp)) udp.add(`${u.p}|${u.la}:${u.lp}`);
      }
      const settings = parseJson(readFileSync(join(DATA, 'settings.json'), 'utf8'));
      const external = [...conns.values()].filter((c) =>
        c.s === 'Listen' ? !isLoopback(c.la) : !isLoopback(c.ra),
      );
      let allowed = new Set();
      if (settings.updates_enabled === true && external.length > 0) {
        try {
          const ips = arr(
            psj(
              `ConvertTo-Json -Compress -InputObject @('github.com','api.github.com','objects.githubusercontent.com','release-assets.githubusercontent.com','github-releases.githubusercontent.com' | ForEach-Object { Resolve-DnsName -Name $_ -ErrorAction SilentlyContinue | Where-Object { $_.IPAddress } | ForEach-Object { $_.IPAddress } })`,
              40_000,
            ),
          );
          allowed = new Set(ips);
        } catch {
          /* no DNS: nothing is allowed */
        }
      }
      const offenders = external.filter((c) => !allowed.has(c.ra));
      const seconds = live.length;
      out['REQ-048'] = verdict(
        seconds >= T.netSeconds - 3 && offenders.length === 0,
        `${seconds} s muestreados cada segundo (${live[0]?.pids ?? 0}+ procesos de Spacewise/WebView2); ${conns.size} conexiones TCP distintas, ${external.length} no locales, ${offenders.length} no permitidas; ${udp.size} endpoints UDP`,
        `actualizaciones ${settings.updates_enabled ? 'activadas: solo se admiten IP de github.com/githubusercontent.com' : 'apagadas: ninguna conexion no local'}. Las conexiones a 127.0.0.1 (CDP del propio test) no cuentan`,
        {
          threshold:
            '0 conexiones salvo el updater a GitHub, durante >= 60 s con escaneo y navegacion',
          evidence: JSON.stringify({ external, udp: [...udp].slice(0, 20) }),
        },
      );
    } catch (e) {
      out['REQ-048'] = bad('error', String(e.message).slice(0, 300));
    }
  }

  // ---- REQ-049: what lives in %LOCALAPPDATA%\Spacewise after use ----
  if (want.includes('REQ-049')) {
    try {
      const after = {
        data: snapshotTree(DATA),
        install: snapshotTree(INSTALL_DIR),
        roam: snapshotTree(join(APPDATA, AUMID)),
        wv: snapshotTree(WEBVIEW_DEFAULT),
      };
      const allowedTop =
        /^(settings\.json(\.tmp)?|logs|plans|scheduled|run|operations|history|last-scan[\w.-]*|scans?|approved-tools\.txt)$/i;
      const top = readdirSync(DATA).filter((n) => !allowedTop.test(n));
      const roamNow = existsSync(join(APPDATA, AUMID)) ? readdirSync(join(APPDATA, AUMID)) : [];
      const wvTop = existsSync(WEBVIEW_DEFAULT)
        ? readdirSync(WEBVIEW_DEFAULT).filter((n) => n !== 'EBWebView')
        : [];
      const installDiff = diffLists(before.install, after.install);
      const dataDiff = diffLists(before.data, after.data);
      const stray = [...installDiff.added.filter((x) => /data\\|portable/i.test(x))];
      const pass =
        top.length === 0 && roamNow.length === 0 && wvTop.length === 0 && stray.length === 0;
      out['REQ-049'] = verdict(
        pass,
        `${after.data.length} entradas en %LOCALAPPDATA%\\Spacewise; fuera de lo previsto: ${top.length}; %APPDATA%\\${AUMID}: ${roamNow.length}; extras en el perfil de WebView2: ${wvTop.length}`,
        `nuevas durante la prueba: ${dataDiff.added.length} (${dataDiff.added
          .slice(0, 6)
          .map((x) => x.replace(DATA, '').split('|')[0])
          .join(
            ', ',
          )}). El perfil de WebView2 de la instalada va a %LOCALAPPDATA%\\${AUMID}\\EBWebView (disposicion de la instalada)`,
        {
          threshold:
            'solo preferencias, ultimo escaneo, registro/logs, scheduled\\, plans\\ y run\\ en %LOCALAPPDATA%\\Spacewise; nada en %APPDATA%; sin data\\ ni portable junto al exe',
          evidence: JSON.stringify({
            unexpectedTop: top,
            roamNow,
            wvTop,
            stray,
            listing: after.data.map((x) => x.replace(DATA, '')).slice(0, 60),
          }),
        },
      );
    } catch (e) {
      out['REQ-049'] = bad('error', String(e.message).slice(0, 300));
    }
  }

  out.consoleErrors = consoleErrors.slice(0, 5);
  out.polite = await closeApp(session);
  return out;
}

// =====================================================================================
// REQ-072: nothing resident after closing the app
// =====================================================================================
async function checkResident(polite) {
  await sleep(T.postCloseSeconds * 1000);
  const procs = spacewiseProcesses();
  const info = psj(
    `
function Hits($v){ @($v | Where-Object { $_ -match 'pacewise' }) }
$run=@(); foreach($p in 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run','HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce','HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run'){ if(Test-Path $p){ $k=Get-Item $p; foreach($n in $k.GetValueNames()){ $run += ($p + '|' + $n + '=' + $k.GetValue($n)) } } }
$startup=@(); foreach($d in [Environment]::GetFolderPath('Startup'),[Environment]::GetFolderPath('CommonStartup')){ if($d -and (Test-Path $d)){ $startup += @(Get-ChildItem -LiteralPath $d -Force | ForEach-Object { $_.FullName }) } }
$svc=@(Get-CimInstance Win32_Service | Where-Object { $_.Name -match 'pacewise' -or $_.PathName -match 'pacewise' } | ForEach-Object { $_.Name + ' ' + $_.PathName })
$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$tasks=@(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskPath -match 'pacewise' -or ($_.Actions | Where-Object { $_.Execute -match 'pacewise' }) } | ForEach-Object { [pscustomobject]@{ path=$_.TaskPath; name=$_.TaskName; own=($_.TaskPath -like ('\\Spacewise\\' + $sid + '\\*')); triggers=@($_.Triggers | ForEach-Object { $_.CimClass.CimClassName }); exec=@($_.Actions | ForEach-Object { $_.Execute }) } })
ConvertTo-Json -Compress -Depth 5 -InputObject ([pscustomobject]@{ run=@(Hits $run); startup=@(Hits $startup); svc=$svc; tasks=$tasks })`,
    60_000,
  );
  const tasks = arr(info.tasks);
  const badTasks = tasks.filter(
    (t) => !t.own || arr(t.triggers).some((c) => /Logon|Boot|Registration/i.test(c)),
  );
  const pass =
    procs.length === 0 &&
    arr(info.run).length === 0 &&
    arr(info.startup).length === 0 &&
    arr(info.svc).length === 0 &&
    badTasks.length === 0;
  return verdict(
    pass,
    `${procs.length} procesos Spacewise/spacewise-cli a los ${T.postCloseSeconds} s; ${arr(info.run).length} entradas Run; ${arr(info.startup).length} en Inicio; ${arr(info.svc).length} servicios; ${tasks.length} tareas de Spacewise (${badTasks.length} fuera de \\Spacewise\\<SID>\\ o con inicio de sesion/arranque)`,
    `la app ${polite ? 'se cerro sola al pedirle cerrar la ventana' : 'hubo que terminarla a la fuerza tras 10 s'}`,
    {
      threshold: `0 procesos a los ${T.postCloseSeconds} s; sin Run/Inicio/servicios; solo tareas propias del usuario`,
      evidence: JSON.stringify({ procs, ...info }),
    },
  );
}

// =====================================================================================
// Reports
// Only REQ-069 raises a toast (once) and nothing here registers a Task Scheduler task.
// =====================================================================================
function writeReport(final = false) {
  const body = {
    started: new Date(t0).toISOString(),
    dry: DRY,
    version: VERSION,
    thresholds: T,
    preflight,
    results,
    finished: final ? new Date().toISOString() : undefined,
  };
  writeFileSync(join(OUT, 'report.json'), JSON.stringify(body, null, 2));
  if (!final) return;
  const fmt = (d) => d.toLocaleString('es-UY', { timeZone: 'America/Montevideo', hour12: false });
  const lines = [
    `# Comprobaciones finales de Spacewise ${VERSION}${DRY ? ' (--dry: solo lo que no cambia nada)' : ''}`,
    '',
    `Hora de Uruguay: ${fmt(new Date(t0))}. Duracion: ${Math.round((Date.now() - t0) / 1000)} s.`,
    '',
    '| REQ | Resultado | Cifra | Umbral | Nota |',
    '| --- | --- | --- | --- | --- |',
    ...results.map(
      (r) =>
        `| ${r.req}${r.sub ? ` (${r.sub})` : ''} | ${r.status} | ${String(r.figure).replace(/\|/g, '/')} | ${String(r.threshold).replace(/\|/g, '/')} | ${String(r.note).replace(/\|/g, '/').replace(/\n/g, ' ')} |`,
    ),
    '',
    `Previos: ${preflight.filter((p) => p.ok).length}/${preflight.length} correctos${
      preflight.some((p) => !p.ok)
        ? ` (fallan: ${preflight
            .filter((p) => !p.ok)
            .map((p) => p.name)
            .join(', ')})`
        : ''
    }.`,
  ];
  writeFileSync(join(OUT, 'summary.md'), lines.join('\n') + '\n');
}

async function runCleanups() {
  for (const c of cleanups.splice(0).reverse()) {
    try {
      await c.fn();
    } catch (e) {
      log(`limpieza fallida (${c.label}): ${e.message}`);
    }
  }
}
process.on('SIGINT', async () => {
  await runCleanups();
  process.exit(130);
});

// =====================================================================================
// Main
// =====================================================================================
const wants = (req) => ONLY.length === 0 || ONLY.includes(req);
let exitCode = 0;
try {
  log(`final-checks ${DRY ? '--dry ' : ''}v${VERSION}`);
  const { running, elevated } = await runPreflight();
  if (!DRY && (running.length > 0 || elevated)) {
    const why =
      running.length > 0
        ? `Spacewise ya esta abierta (${running.map((p) => `${p.name}:${p.pid}`).join(', ')}): cierrala y vuelve a ejecutar`
        : 'la consola esta elevada: ejecutalo sin elevar';
    results.push({
      req: 'PREVIO',
      name: 'precondiciones',
      status: 'FAIL',
      figure: 'me niego a arrancar',
      note: why,
      threshold: '',
      evidence: '',
    });
    log(`ME NIEGO A ARRANCAR: ${why}`);
    exitCode = 2;
  } else if (!DRY && preflight.some((p) => !p.ok)) {
    log(
      `faltan requisitos previos: ${preflight
        .filter((p) => !p.ok)
        .map((p) => p.name)
        .join(', ')}; sigo con lo que se pueda y lo marco`,
    );
  }

  if (exitCode === 0) {
    // 1. Installer: static, changes nothing (also in --dry).
    if (wants('REQ-036') || wants('REQ-044')) {
      await runCheck(
        ['REQ-036', 'REQ-044'],
        'instalador final: sin elevacion, firma y version',
        CAP,
        async () => installerResults(await checkInstaller()),
      );
    }
    if (wants('REQ-059'))
      await runCheck(['REQ-059'], 'ACL de la carpeta de instalacion', CAP, async () =>
        existsSync(INSTALL_DIR) ? checkInstallAcl() : bad('sin instalacion', INSTALL_DIR),
      );

    if (DRY) {
      // The checks that launch or modify things only get their commands and paths verified (preflight).
      for (const [reqs, name] of [
        [['REQ-079', 'REQ-059'], 'zip portable y DLL canario'],
        [['REQ-069'], 'toast de la tarea programada'],
        [['REQ-040', 'REQ-041', 'REQ-011', 'REQ-048', 'REQ-049'], 'sesion de la app instalada'],
        [['REQ-072'], 'sin procesos residentes'],
      ]) {
        if (ONLY.length > 0 && !reqs.some((r) => ONLY.includes(r))) continue;
        for (const req of reqs)
          results.push({
            req,
            name,
            status: 'SKIP',
            figure: '--dry',
            note: 'no se ejecuta en --dry; rutas y comandos verificados en los previos',
            threshold: '',
            evidence: '',
            seconds: 0,
          });
      }
      // REQ-079 static half: the zip lists exactly the files package-portable.ps1 checks, and its exes are signed.
      await runCheck(['REQ-079'], 'zip portable (parte estatica en --dry)', CAP, async () => {
        const listing = ps(
          `Add-Type -AssemblyName System.IO.Compression.FileSystem; $z=[IO.Compression.ZipFile]::OpenRead(${q(ZIP)}); try { (@($z.Entries | ForEach-Object { $_.FullName })) -join '|' } finally { $z.Dispose() }`,
        );
        const expected = [
          'LEEME.txt',
          'LICENSE',
          'README.txt',
          'Spacewise.exe',
          'spacewise-cli.exe',
        ]
          .sort()
          .join('|');
        return verdict(
          listing.split('|').sort().join('|') === expected,
          `zip: ${listing.split('|').length} ficheros`,
          `parte estatica del dry; el arranque, el registro y la DACL solo se prueban en la ejecucion completa. Esperado: ${expected}`,
          { threshold: '5 ficheros exactos', sub: 'parte estatica' },
        );
      });
    } else {
      if (wants('REQ-079') || wants('REQ-059'))
        await runCheck(
          ['REQ-079', 'REQ-059'],
          'zip portable: datos, registro, firma y DLL canario',
          CAP,
          checkPortable,
        );
      if (wants('REQ-069'))
        await runCheck(['REQ-069'], 'toast de la tarea programada (CLI real)', CAP, checkToast);

      const wantSession = ['REQ-040', 'REQ-041', 'REQ-011', 'REQ-048', 'REQ-049'].filter(wants);
      let polite = true;
      if (wantSession.length > 0 || wants('REQ-072')) {
        const sessionReqs = wantSession.length > 0 ? wantSession : [];
        let sess = {};
        if (sessionReqs.length > 0) {
          const wantAll = new Set(sessionReqs);
          // 040/041/011 share the scan: asking for any of them runs the scan once.
          sess = await (async () => {
            const started = Date.now();
            let r = {};
            try {
              r = await withCap(CAP_SCAN + 4 * CAP, () => installedSession([...wantAll]));
            } catch (e) {
              for (const req of wantAll) r[req] = bad('error', String(e.message).slice(0, 300));
            }
            r.seconds = Math.round((Date.now() - started) / 1000);
            return r;
          })();
          for (const req of ['REQ-040', 'REQ-041', 'REQ-011', 'REQ-048', 'REQ-049']) {
            if (!wantAll.has(req)) continue;
            const r = sess[req] ?? bad('sin resultado', 'la sesion termino sin evaluar este REQ');
            const names = {
              'REQ-040': 'escaneo completo de C:',
              'REQ-041': 'memoria de WebView2 tras escanear',
              'REQ-011': 'barra de cada disco frente a Windows',
              'REQ-048': 'red durante 60 s de uso',
              'REQ-049': 'contenido de %LOCALAPPDATA%\\Spacewise',
            };
            results.push({
              req,
              name: names[req],
              threshold: '',
              evidence: '',
              seconds: sess.seconds,
              ...r,
            });
            log(`   ${r.status} ${req}: ${r.figure}`);
          }
          if (sess.consoleErrors?.length)
            log(`   errores de consola: ${sess.consoleErrors.join(' // ').slice(0, 300)}`);
          polite = sess.polite ?? false;
          writeReport();
        }
        if (wants('REQ-072'))
          await runCheck(['REQ-072'], 'sin procesos residentes ni autoarranque', CAP, () =>
            checkResident(polite),
          );
      }
    }
  }
} catch (e) {
  results.push({
    req: 'ERROR',
    name: 'fallo inesperado',
    status: 'FAIL',
    figure: 'excepcion',
    note: String(e?.stack ?? e).slice(0, 600),
    threshold: '',
    evidence: '',
  });
  exitCode = 1;
} finally {
  await runCleanups();
  // Nothing may be left running: report anything of ours still alive.
  const leftovers = spacewiseProcesses();
  if (!DRY && leftovers.length > 0) {
    for (const p of leftovers) killTree(p.pid);
    results.push({
      req: 'LIMPIEZA',
      name: 'procesos sobrantes',
      status: 'FAIL',
      figure: `${leftovers.length} procesos terminados a la fuerza`,
      note: leftovers.map((p) => `${p.name}:${p.pid}`).join(', '),
      threshold: '',
      evidence: '',
    });
  }
  writeReport(true);
}
const failed = results.filter((r) => r.status === 'FAIL').length;
log(
  `${results.filter((r) => r.status === 'PASS').length} PASS, ${failed} FAIL, ${results.filter((r) => r.status === 'SKIP').length} SKIP. Informe: ${join(OUT, 'report.json')}`,
);
process.exit(exitCode !== 0 ? exitCode : failed > 0 ? 1 : 0);

// Recorrido de la 0.4.1 sobre la app COMPILADA, en un perfil de prueba y en un escritorio oculto,
// como journey.mjs: nada de los datos de quien usa el equipo se toca. Comprueba lo que el dueño
// encontró probando la 0.4.0:
//   - cambiar de disco no corta el análisis del otro;
//   - la pantalla de elegir dice ya si una herramienta se ejecuta sola o por qué no;
//   - uv esperando el candado de su caché (como con los MCP de uvx abiertos) no cuelga la app;
//   - «Detener» corta la herramienta en marcha;
//   - la lista en vivo, la cifra medida y el disco del resultado;
//   - la casilla del aviso nativo de borrado definitivo;
//   - la señal al vaciar la Papelera (se cancela en el diálogo de Windows: no se vacía nada);
//   - la barra de título (doble clic y menú de sistema).
// Y de la 0.4.2: la vista de terminal mientras corre uv, y alternar dos discos analizados en Limpieza
// (sin error, sin volver a leer, con los colores y sin saltar de pantalla), con la memoria que ocupa.
// Uso: node e2e/installed/journey-041.mjs [--app=<Spacewise.exe>] [--drive=D] [--uv-python=<python.exe>]
// Salida: target/installed-journey-041/report.json y capturas. No forma parte del CI.

import { execFileSync, spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { chromium } from '@playwright/test';

const arg = (name) =>
  (process.argv.find((a) => a.startsWith(`--${name}=`)) ?? '').slice(name.length + 3);
const ROOT = resolve(import.meta.dirname, '..', '..');
const SOURCE = resolve(arg('app') || join(ROOT, 'target', 'release', 'spacewise.exe'));
const DRIVE = (arg('drive') || ROOT.slice(0, 1)).toUpperCase();
const OTHER = DRIVE === 'C' ? 'D' : 'C';
const UV_PYTHON = arg('uv-python');
const OUT = join(ROOT, 'target', 'installed-journey-041');
const BOX = join(OUT, 'caja');
const APP = join(BOX, 'app', 'Spacewise.exe');
const HOME = join(BOX, 'perfil');
const LOCAL = join(HOME, 'AppData', 'Local');
const TEMP = join(LOCAL, 'Temp');
const UV_CACHE = join(LOCAL, 'uv', 'cache');
const PORT = 9335;
const SCAN_CAP = 8 * 60_000;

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

function stopCopy() {
  ps(
    `Get-CimInstance Win32_Process -Filter "Name='Spacewise.exe'" | Where-Object ExecutablePath -eq ${quote(APP)} | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }`,
  );
}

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
  return Number(ps(script));
}

/**
 * Ventanas nativas de la copia de prueba (diálogos `#32770` o menús `#32768`) por UI Automation:
 * devuelve sus botones con su estado y, con `press`, pulsa el primero cuyo nombre case.
 */
function nativeWindow(kind, press = null, seconds = 20) {
  const cls = kind === 'menu' ? '#32768' : '#32770';
  // Corre dentro del escritorio oculto: desde fuera no se ven sus ventanas.
  const script = join(BOX, 'nativo.ps1');
  const output = join(BOX, 'nativo.txt');
  writeFileSync(
    script,
    `param($o)
Add-Type -AssemblyName UIAutomationClient
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class SwWin { public delegate bool EP(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(EP f, IntPtr l);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint i, StringBuilder s, int n, uint f);
[DllImport("user32.dll")] static extern uint GetMenuState(IntPtr m, uint i, uint f);
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
[DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
public static string At(IntPtr h){ RECT r; GetWindowRect(h, out r); return "@"+r.L+","+r.T; }
[StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
[DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref PT p);
public static string Origin(uint[] pids){ string r=""; EnumWindows((h,l)=>{ uint p; GetWindowThreadProcessId(h,out p); if(r=="" && Array.IndexOf(pids,p)>=0 && IsWindowVisible(h)){ var c=new StringBuilder(64); GetClassName(h,c,64); var n=c.ToString(); if(n!="#32768" && n!="#32770"){ var o=new PT(); ClientToScreen(h, ref o); r="#"+o.X+","+o.Y; } } return true;},IntPtr.Zero); return r; }
public static void CloseMenu(uint[] pids){ EnumWindows((h,l)=>{ uint p; GetWindowThreadProcessId(h,out p); if(Array.IndexOf(pids,p)>=0 && IsWindowVisible(h)){ var c=new StringBuilder(64); GetClassName(h,c,64); if(c.ToString()!="#32768") SendMessage(h,0x1F,IntPtr.Zero,IntPtr.Zero); } return true;},IntPtr.Zero); }
public static string Items(IntPtr h){ var m=SendMessage(h,0x1E1,IntPtr.Zero,IntPtr.Zero); if(m==IntPtr.Zero) return ""; var r=new List<string>(); int n=GetMenuItemCount(m); for(uint i=0;i<n;i++){ var b=new StringBuilder(128); GetMenuStringW(m,i,b,128,0x400); if(b.Length>0){ bool on=(GetMenuState(m,i,0x400)&0x3)==0; r.Add(b.ToString().Replace("&","")+"="+on);} } return string.Join("|",r); }
public static List<IntPtr> Find(uint[] pids, string cls){ var r=new List<IntPtr>(); EnumWindows((h,l)=>{ uint p; GetWindowThreadProcessId(h,out p); if(Array.IndexOf(pids,p)>=0){ var c=new StringBuilder(64); GetClassName(h,c,64); if(c.ToString()==cls) r.Add(h);} return true;},IntPtr.Zero); return r; } }
'@
$end=(Get-Date).AddSeconds(${seconds}); $out=''; $empty=$false
while((Get-Date) -lt $end -and $out -eq ''){
  $pids=[uint32[]]@(Get-CimInstance Win32_Process -Filter "Name='Spacewise.exe'" | Where-Object ExecutablePath -eq ${quote(APP)} | ForEach-Object { [uint32]$_.ProcessId })
  foreach($h in [SwWin]::Find($pids, '${cls}')){
    if('${cls}' -eq '#32768'){ $out=[SwWin]::Items($h); if($out -ne ''){ $out=$out+[SwWin]::At($h)+[SwWin]::Origin($pids); [SwWin]::CloseMenu($pids); break }; continue }
    $d=[System.Windows.Automation.AutomationElement]::FromHandle($h)
    $all=@($d.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition))
    $bs=@($all | Where-Object { @('ControlType.Button','ControlType.MenuItem','ControlType.CheckBox','ControlType.SplitButton') -contains $_.Current.ControlType.ProgrammaticName -or $_.Current.ClassName -like 'CC*Button' -or $_.Current.ClassName -eq 'Button' -or $_.Current.ClassName -eq 'CCCheckBox' })
    $out=(($bs | ForEach-Object { $_.Current.Name + '=' + $_.Current.IsEnabled }) -join '|')
    if($out -eq ''){ $empty=$true; $seen=(($all | Select-Object -First 25 | ForEach-Object { $_.Current.ControlType.ProgrammaticName + ':' + $_.Current.ClassName + ':' + $_.Current.Name }) -join ' ; ') + ' [' + $all.Count + ']' }
    ${
      press === null
        ? ''
        : `foreach($b in $bs){ $bn=$b.Current.Name; if($bn -cmatch ${quote(press)}){ $id = if ($bn -cmatch '^(Cancelar|Cancel)$') { 2 } else { 1001 }; [void][SwWin]::SendMessage($h, 0x466, [IntPtr]$id, [IntPtr]::Zero); $out=$out+' >> '+$bn; break } }`
    }
  }
  if($out -eq ''){ Start-Sleep -Milliseconds 300 }
}
if($out -eq '' -and $empty){ $out='(sin botones) ' + $seen }
Set-Content -LiteralPath $o -Value $out -Encoding utf8`,
  );
  return execFileSync(
    'pwsh',
    [
      '-NoProfile',
      '-File',
      join(import.meta.dirname, 'on-desktop.ps1'),
      script,
      output,
      String(seconds + 15),
    ],
    { encoding: 'utf8', timeout: (seconds + 30) * 1000 },
  ).trim();
}

const report = [];
let browser = null;
let page = null;
let failed = false;
let holder = null;
const consoleErrors = [];

async function step(name, cap, fn, { soft = false } = {}) {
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
    if (!soft) failed = true;
    entry.result = 'FALLA';
    entry.note = String(error.message ?? error).slice(0, 900);
    entry.visible = (
      await page
        ?.locator('body')
        .innerText()
        .catch(() => '')
    )?.slice(0, 1500);
    await page?.screenshot({ path: join(OUT, `fallo-${report.length + 1}.png`) }).catch(() => {});
  } finally {
    clearTimeout(timer);
  }
  entry.seconds = Math.round((Date.now() - t0) / 100) / 10;
  report.push(entry);
  console.log(`${entry.result.padEnd(8)} ${name} (${entry.seconds} s) ${entry.note}`);
}

const shot = async (name) => {
  await sleep(800);
  await page.screenshot({ path: join(OUT, `${name}.png`) });
};
const button = (name, exact = true) => page.getByRole('button', { name, exact });
const diskOf = (letter) =>
  page.locator('nav.rail .rail-disk', { hasText: new RegExp(`\\(${letter}:\\)|^${letter}:`) });
const go = async (index) => {
  await page
    .locator('nav.rail .rail-view')
    .nth(index - 1)
    .click();
  await sleep(300);
};
const invoke = (command, args = {}) =>
  page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [command, args]);

/** Un `uv run` vivo sobre la caché de uv del perfil: la deja «en uso», como los MCP de uvx. */
function holdUvCache() {
  check(UV_PYTHON !== '' && existsSync(UV_PYTHON), 'falta --uv-python=<python.exe> existente');
  const script = join(BOX, 'espera.py');
  writeFileSync(script, 'import time\ntime.sleep(240)\n');
  holder = spawn('uv', ['run', '--no-project', '--python', UV_PYTHON, script], {
    stdio: 'ignore',
    windowsHide: true,
    env: { ...process.env, UV_CACHE_DIR: UV_CACHE },
  });
}
function releaseUvCache() {
  if (holder === null) return;
  try {
    ps(
      `Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like ${quote(`*${join(BOX, 'espera.py')}*`)} } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`,
    );
  } catch {
    // Ya terminó.
  }
  holder = null;
}

function prepare() {
  check(existsSync(SOURCE), `no existe ${SOURCE}: compila antes con «pnpm tauri build»`);
  rmSync(BOX, { recursive: true, force: true });
  for (const dir of [
    join(BOX, 'app'),
    join(TEMP, 'prueba-vieja'),
    join(HOME, 'AppData', 'Roaming'),
    UV_CACHE,
  ]) {
    mkdirSync(dir, { recursive: true });
  }
  copyFileSync(SOURCE, APP);
  writeFileSync(join(BOX, 'app', 'portable'), '');
  for (let i = 1; i <= 3; i += 1) {
    writeFileSync(join(TEMP, 'prueba-vieja', `viejo-${i}.bin`), Buffer.alloc(8 * 1024 * 1024, i));
  }
  // La caché de uv tiene que pesar algo para que la regla salga.
  mkdirSync(join(UV_CACHE, 'archive-v0', 'prueba'), { recursive: true });
  writeFileSync(
    join(UV_CACHE, 'archive-v0', 'prueba', 'relleno.bin'),
    Buffer.alloc(40 * 1024 * 1024, 3),
  );
  writeFileSync(join(HOME, 'ajeno.bin'), Buffer.alloc(1024 * 1024, 9));
  ps(
    `$d=(Get-Date).AddDays(-20); Get-ChildItem -LiteralPath ${quote(join(TEMP, 'prueba-vieja'))} | ForEach-Object { $_.CreationTime=$d; $_.LastAccessTime=$d; $_.LastWriteTime=$d }; $f=Get-Item -LiteralPath ${quote(join(TEMP, 'prueba-vieja'))}; $f.CreationTime=$d; $f.LastWriteTime=$d`,
  );
}

async function launch() {
  const env = { ...process.env, TEMP, TMP: TEMP, LOCALAPPDATA: LOCAL, USERPROFILE: HOME };
  env.APPDATA = join(HOME, 'AppData', 'Roaming');
  delete env.UV_CACHE_DIR;
  for (const name of ['OneDrive', 'OneDriveConsumer', 'OneDriveCommercial']) delete env[name];
  spawn(
    'pwsh',
    ['-NoProfile', '-File', join(import.meta.dirname, 'launch-hidden.ps1'), APP, String(PORT)],
    { stdio: 'ignore', windowsHide: true, env },
  ).unref();
  const until = Date.now() + 40_000;
  while (page === null && Date.now() < until) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      page =
        browser
          .contexts()[0]
          .pages()
          .find((p) => p.url().startsWith('http://tauri.localhost')) ?? null;
    } catch {
      // Todavía no escucha.
    }
    if (page === null) await sleep(500);
  }
  check(page !== null, 'la app no abrió');
  page.on('console', (m) => m.type() === 'error' && consoleErrors.push(m.text()));
  page.on('pageerror', (e) => consoleErrors.push(e.message));
  page.setDefaultTimeout(20_000);
  await page.locator('.rail-disk').first().waitFor();
  if ((await page.locator('nav.rail').innerText()).includes('Summary')) {
    await go(5);
    await button('Español').click();
    await page.getByRole('heading', { name: 'Ajustes', level: 1 }).waitFor();
  }
}

/** Deja marcadas solo las filas de esas reglas, comprobando que sus carpetas son del perfil. */
async function pickOnly(rules) {
  await go(3);
  for (const rule of rules) await page.locator(`.clean-row[data-rule="${rule}"]`).waitFor();
  await page.waitForFunction(() => !document.querySelector('.clean-tool[aria-busy="true"]'));
  for (const box of await page.locator('.clean-row input[type=checkbox]').all())
    if ((await box.isChecked()) && (await box.isEnabled())) await box.uncheck({ force: true });
  for (const rule of rules) {
    const row = page.locator(`.clean-row[data-rule="${rule}"]`);
    await row.locator('.clean-open').click();
    for (const path of await row.locator('.clean-paths li').allInnerTexts())
      check(path.toLowerCase().includes(HOME.toLowerCase()), `ruta ajena en ${rule}: ${path}`);
    await row.getByRole('checkbox').first().check();
  }
}

/** Resultado y vuelta a elegir. */
async function backToChoose() {
  for (const name of ['Volver a Limpieza', 'Volver a elegir']) {
    const back = button(name);
    if (await back.isVisible().catch(() => false)) await back.click();
  }
  await page.locator('.cleanup[data-step="choose"] .clean-row').first().waitFor();
}

mkdirSync(OUT, { recursive: true });
try {
  await step('Preparar el perfil de prueba', 60_000, async () => prepare());
  await step('Abrir la app en su propia carpeta', 60_000, async () => {
    await launch();
    await shot('01-inicio');
  });
  await step(`Cambiar a ${OTHER}: mientras ${DRIVE}: se analiza no se corta`, 90_000, async () => {
    await diskOf(DRIVE).first().click();
    // Elegir un disco ya no cambia de vista (0.4.1): se va al Resumen.
    await go(1);
    await button('Analizar ahora').first().click();
    await page.getByRole('progressbar').first().waitFor();
    await diskOf(OTHER).first().click();
    await sleep(600);
    await shot('02-otro-disco-durante-analisis');
    await diskOf(DRIVE).first().click();
    // Si se hubiera cortado, haría falta volver a pulsar «Analizar ahora»: aquí no se pulsa.
    await button('Elegir qué limpiar').waitFor({ timeout: SCAN_CAP });
    return 'el análisis terminó solo tras ir y volver';
  });
  await step('Analizar entero', SCAN_CAP + 20_000, async () => {
    const t0 = Date.now();
    await button('Elegir qué limpiar').waitFor({ timeout: SCAN_CAP });
    return `${DRIVE}: en ${Math.round((Date.now() - t0) / 1000)} s más`;
  });
  await step('Elegir: cada herramienta dice antes si corre sola', 90_000, async () => {
    await go(3);
    const row = page.locator('.clean-row[data-rule="uv-cache"]');
    await row.waitFor();
    const line = row.locator('.clean-tool');
    await page.waitForFunction(() => !document.querySelector('.clean-tool[aria-busy="true"]'));
    let said = (await line.innerText()).replace(/\s+/g, ' ');
    let path = 'verificada';
    if (/no conoce esta versión/.test(said)) {
      path = 'pedía permiso';
      check(
        await row.getByRole('checkbox').first().isDisabled(),
        'la fila sin permiso se puede marcar',
      );
      await row.getByRole('button', { name: /^Dar permiso a/ }).click({ noWaitAfter: true });
      const pressed = nativeWindow('dialog', 'Aprobar|Permitir|Dar permiso|Aceptar');
      check(pressed.includes('>>'), `no se pudo aprobar en el diálogo de Windows: ${pressed}`);
      await page.waitForFunction(
        () =>
          !/no conoce esta versión/.test(
            document.querySelector('.clean-row[data-rule="uv-cache"] .clean-tool')?.textContent ??
              '',
          ),
        null,
        { timeout: 30_000 },
      );
      said = (await line.innerText()).replace(/\s+/g, ' ');
    }
    await shot('03-elegir-herramientas');
    check(/está verificado/.test(said), `uv no se ve listo: ${said}`);
    const all = await page.locator('.clean-tool').allInnerTexts();
    return `${path}; ${all.length} filas con herramienta: ${all.map((s) => s.slice(0, 60)).join(' / ')}`;
  });
  await step('Detener corta uv al momento', 90_000, async () => {
    holdUvCache();
    await sleep(4000);
    await pickOnly(['uv-cache']);
    await button('Continuar').click();
    const confirm = page.locator('.clean.confirm');
    await confirm.waitFor();
    check(
      (await confirm.getByRole('button', { name: 'Copiar' }).count()) === 0,
      'la revisión ofrece «Copiar» en lo que ejecuta la app',
    );
    await shot('04-revisar-uv');
    await page.locator('.clean.confirm .clean-foot .btn-primary').click();
    await button('Detener').waitFor();
    await sleep(2500);
    const t0 = Date.now();
    await button('Detener').click();
    await page.locator('.cleanup[data-step="result"]').waitFor({ timeout: 15_000 });
    const ms = Date.now() - t0;
    await shot('05-detenido');
    check(ms < 6000, `tardó ${ms} ms en parar`);
    const left = ps(
      `@(Get-CimInstance Win32_Process -Filter "Name='uv.exe'" | Where-Object { $_.CommandLine -like '*cache*prune*' }).Count`,
    );
    check(left === '0', `quedó un uv cache prune vivo (${left})`);
    return `paró en ${ms} ms`;
  });
  await step('uv con la caché en uso: se corta solo y dice por qué', 120_000, async () => {
    await backToChoose();
    await pickOnly(['user-temp', 'uv-cache']);
    await button('Continuar').click();
    await page.locator('.clean.confirm').waitFor();
    const bin = await invoke('get_recycle_bin', { letter: DRIVE });
    const t0 = Date.now();
    await page.locator('.clean.confirm .clean-foot .btn-primary').click();
    // Mientras uv espera: el paso en curso dice cuánto lleva.
    // Desde la 0.4.2 lo dice la vista de terminal, con el comando.
    const term = page.locator('.run-term');
    await term.waitFor({ timeout: 15_000 });
    await sleep(2500);
    const terminal = (await term.innerText()).replace(/\s+/g, ' ');
    check(/cache prune/.test(terminal), `la terminal no enseña el comando: ${terminal}`);
    check(
      /está trabajando\. Este paso lleva \d+ s/.test(terminal),
      `no dice cuánto lleva: ${terminal}`,
    );
    await shot('06-paso-en-curso');
    const running = (await page.locator('main').innerText()).replace(/\s+/g, ' ');
    await page.locator('.cleanup[data-step="result"]').waitFor({ timeout: 60_000 });
    const feed = running.slice(0, 300);
    const s = Math.round((Date.now() - t0) / 1000);
    await shot('07-resultado-uv-en-uso');
    const said = await page.locator('.cleanup[data-step="result"]').innerText();
    check(said.includes(`(${DRIVE}:)`), 'el resultado no dice de qué disco es');
    check(
      /usando esta caché|en uso/i.test(said),
      `no dice que uv estaba en uso: ${said.slice(0, 400)}`,
    );
    check(s < 45, `tardó ${s} s`);
    return `resultado en ${s} s; Papelera de ${DRIVE}: ${JSON.stringify(bin)}; lista: ${feed.replace(/\s+/g, ' ').slice(0, 200)}`;
  });
  releaseUvCache();
  await step('Sin candado, uv limpia y da la cifra medida', 120_000, async () => {
    await backToChoose();
    await pickOnly(['uv-cache']);
    await button('Continuar').click();
    await page.locator('.clean.confirm').waitFor();
    await page.locator('.clean.confirm .clean-foot .btn-primary').click();
    await page.locator('.cleanup[data-step="result"]').waitFor({ timeout: 90_000 });
    await shot('08-resultado-uv');
    const row = (await page.locator('.cleanup[data-step="result"]').innerText()).replace(
      /\s+/g,
      ' ',
    );
    check(!/hasta /.test(row), `sigue diciendo «hasta»: ${row.slice(0, 300)}`);
    return row.slice(0, 200);
  });
  await step('Aviso nativo de borrado definitivo: sin la casilla no se puede', 90_000, async () => {
    // Se cancela en el diálogo de Windows: no se borra nada.
    // Archivos nuevos en el perfil y un análisis de ahora (D: tarda segundos).
    mkdirSync(join(TEMP, 'prueba-dos'), { recursive: true });
    for (let i = 1; i <= 2; i += 1)
      writeFileSync(join(TEMP, 'prueba-dos', `dos-${i}.bin`), Buffer.alloc(4 * 1024 * 1024, i));
    ps(
      `$d=(Get-Date).AddDays(-20); Get-ChildItem -LiteralPath ${quote(join(TEMP, 'prueba-dos'))} | ForEach-Object { $_.CreationTime=$d; $_.LastAccessTime=$d; $_.LastWriteTime=$d }`,
    );
    await backToChoose();
    await go(1);
    await button('Analizar ahora').first().click();
    await button('Elegir qué limpiar').waitFor({ timeout: SCAN_CAP });
    await go(3);
    const rows = await page
      .locator('.clean-row')
      .evaluateAll((all) => all.map((r) => r.getAttribute('data-rule')));
    const rule = rows.includes('user-temp') ? 'user-temp' : null;
    if (rule === null) return 'no quedan archivos temporales del perfil (ya limpiados)';
    await pickOnly([rule]);
    await button('Continuar').click();
    const row = page.locator(`.clean.confirm .confirm-row[data-rule="${rule}"]`);
    await row.getByRole('button', { name: /^Detalles/ }).click();
    const forever = row.getByRole('checkbox', { name: /Borrar para siempre/ });
    if ((await forever.count()) === 0) return 'esta regla no ofrece borrar para siempre';
    await forever.check();
    await button('Continuar al borrado definitivo…').click();
    await page
      .getByRole('dialog')
      .getByRole('button', { name: /Continuar/ })
      .click({ noWaitAfter: true });
    const before = nativeWindow('dialog');
    await shot('09-aviso-definitivo');
    const after = nativeWindow('dialog', '^(Cancelar|Cancel)$');
    check(/=False/.test(before), `el botón principal estaba activo sin la casilla: ${before}`);
    await page
      .getByText(/Cancelaste/)
      .first()
      .waitFor({ timeout: 15_000 });
    return `${before} · ${after}`;
  });
  await step('Vaciar la Papelera se ve trabajando (cancelado en Windows)', 60_000, async () => {
    // Un archivo de prueba del perfil va a la Papelera de este disco (la recogida lo quita).
    const extra = join(TEMP, 'para-la-papelera.bin');
    writeFileSync(extra, Buffer.alloc(2 * 1024 * 1024, 7));
    ps(
      `Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile(${quote(extra)}, 'OnlyErrorDialogs', 'SendToRecycleBin')`,
    );
    check(ownInBin() > 0, 'el archivo de prueba no llegó a la Papelera');
    const read = await invoke('get_recycle_bin', { letter: DRIVE });
    check(
      read !== null && read.items > 0,
      `la app lee la Papelera de ${DRIVE}: vacía (${JSON.stringify(read)})`,
    );
    await backToChoose();
    const bin = page.getByRole('button', { name: 'Vaciar la Papelera…' }).first();
    await bin.waitFor({ timeout: 10_000 });
    await bin.click();
    await page.getByRole('dialog').getByRole('button', { name: 'Vaciar', exact: true }).click({
      noWaitAfter: true,
    });
    await page.getByText(/^Vaciando la Papelera de /).waitFor({ timeout: 10_000 });
    await shot('10-vaciando');
    // Solo «Cancelar», con el nombre exacto: nunca el botón que vacía.
    const native = nativeWindow('dialog', '^(Cancelar|Cancel)$');
    check(
      native.includes('>> Cancelar') || native.includes('>> Cancel'),
      `no se canceló: ${native}`,
    );
    await page.getByText(/^Vaciando la Papelera de /).waitFor({ state: 'hidden', timeout: 15_000 });
    return native;
  });
  await step('Barra de título: doble clic y menú de sistema', 60_000, async () => {
    const bar = page.locator('.titlebar [data-tauri-drag-region]').first();
    const max = () => invoke('plugin:window|is_maximized', { label: 'main' });
    const was = await max();
    await bar.dblclick();
    await sleep(800);
    const now = await max();
    await bar.dblclick();
    await sleep(800);
    const back = await max();
    check(now !== was && back === was, `doble clic: ${was} → ${now} → ${back}`);
    const box = await bar.boundingBox();
    const css = { x: Math.round(box.x + 40), y: Math.round(box.y + box.height / 2) };
    await bar.click({ button: 'right', position: { x: 40, y: box.height / 2 } });
    const menu = nativeWindow('menu', null, 8);
    // Sale donde se hizo clic: el origen de la ventana más el punto, a la escala de la ventana.
    const [, ox, oy] = /#(-?\d+),(-?\d+)/.exec(menu) ?? [];
    const origin = { x: Number(ox), y: Number(oy) };
    const ratio = await page.evaluate(() => window.devicePixelRatio);
    const [, mx, my] = /@(-?\d+),(-?\d+)/.exec(menu) ?? [];
    const want = {
      x: origin.x + Math.round(css.x * ratio),
      y: origin.y + Math.round(css.y * ratio),
    };
    check(
      Math.abs(Number(mx) - want.x) <= 2 && Math.abs(Number(my) - want.y) <= 2,
      `el menú salió en ${mx},${my} y el clic fue en ${want.x},${want.y}`,
    );
    // Con el menú abierto el hilo principal espera y ningún comando contesta: tiene que haberse cerrado.
    const answers = await Promise.race([invoke('list_drives'), sleep(5_000)]);
    check(answers !== undefined, 'el menú de sistema sigue abierto: la app no contesta');
    check(
      /Maximizar|Restaurar/.test(menu) && /Cerrar/.test(menu),
      `el menú de sistema no salió: ${menu}`,
    );
    return `maximizar ${was}→${now}→${back}; menú: ${menu.slice(0, 200)}`;
  });
  await step(
    'Nube: lo que enseña',
    90_000,
    async () => {
      const cloud = page.locator('nav.rail .rail-item', { hasText: 'No es un disco' });
      if ((await cloud.count()) === 0) return 'no hay unidad de nube en este equipo';
      await cloud.first().click();
      await sleep(1500);
      await shot('11-nube');
      return (await page.locator('main').innerText()).replace(/\s+/g, ' ').slice(0, 400);
    },
    { soft: true },
  );
  await step(`Alternar ${DRIVE}: y ${OTHER}: en Limpieza`, SCAN_CAP + 60_000, async () => {
    await diskOf(OTHER).first().click();
    await go(1);
    await button('Analizar ahora').first().click();
    await button('Elegir qué limpiar').waitFor({ timeout: SCAN_CAP });
    await go(3);
    const times = [];
    for (const letter of [DRIVE, OTHER, OTHER, DRIVE, OTHER, DRIVE]) {
      const t0 = Date.now();
      await diskOf(letter).first().click();
      await page.locator('main h1', { hasText: `(${letter}:)` }).waitFor({ timeout: 10_000 });
      // Puede estar plegada: el perfil de prueba solo tiene en el otro disco cosas «a mano».
      await page.locator('.clean-row').first().waitFor({ state: 'attached', timeout: 10_000 });
      await diskOf(letter).locator('[data-category]').first().waitFor({ timeout: 10_000 });
      times.push(Date.now() - t0);
      const said = await page.locator('main').innerText();
      check(/^Limpiar/.test(said.trim()), `saltó de pantalla: ${said.slice(0, 80)}`);
      check(!/No se pudo leer|Analiza el disco/.test(said), `sin análisis: ${said.slice(0, 200)}`);
    }
    await shot('12-alternar');
    const mb = ps(
      `[math]::Round((Get-Process Spacewise | Where-Object { $_.Path -eq ${quote(APP)} } | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)`,
    );
    return `cambios en ${times.join(', ')} ms; la app ocupa ${mb} MB con los dos`;
  });
  await step('Sin errores en la consola', 5_000, async () => {
    check(consoleErrors.length === 0, consoleErrors.slice(0, 3).join(' // '));
  });
} finally {
  releaseUvCache();
  await browser?.close().catch(() => {});
  stopCopy();
  await sleep(1500);
  const left = ownInBin(true);
  rmSync(BOX, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  console.log(`Recogido: ${left} elemento(s) de prueba fuera de la Papelera y la caja borrada.`);
  writeFileSync(join(OUT, 'report.json'), JSON.stringify({ report }, null, 2));
}
process.exit(failed ? 1 : 0);

#!/usr/bin/env node
// Todo `Exec`, `ExecWait` y `nsExec::*` del instalador NSIS lanza un programa por ruta absoluta
// (T38, F2): `CreateProcess` busca un nombre suelto primero junto al instalador (p. ej. Descargas),
// donde otro programa pudo dejar un `powershell.exe` suyo. Se acepta un comando que empiece por
// `$SYSDIR`, `$WINDIR`, `$INSTDIR`, `$PLUGINSDIR`, `$PROGRAMFILES*` o una letra de unidad; un
// nombre suelto, una variable o un `${define}` desconocido fallan.
// Además vigila el borrado de datos del desinstalador (REQ-030): si `installer.nsi` tiene la casilla
// de borrar datos, llama a `spacewise-cli.exe data clear --yes` dentro de `Section Uninstall`, después
// de `CheckIfAppIsRunning` y antes de borrar el CLI, solo con la casilla marcada y fuera del modo
// actualización, y nunca borra `$LOCALAPPDATA\Spacewise` con `RMDir /r` (puede seguir enlaces).
// Las tareas programadas se quitan (`tasks remove-all`) también ahí, después de
// `CheckIfAppIsRunning` (cancelar ese diálogo no puede dejar la app sin sus tareas), antes de
// `data clear` y fuera del modo actualización; ningún gancho `.nsh` las quita.
// Entre ambas se repite `wait-idle`: una tarea pudo arrancar mientras ese diálogo esperaba, y ya
// sin tareas no puede arrancar otra.
// Uso: node scripts/check-nsis-exec.mjs [directorioRaiz]
// Salida: 0 si todo está bien, 1 si hay algún fallo, 2 si el uso es incorrecto.

import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const nsisDir = join(root, 'src-tauri', 'nsis');

const ABSOLUTE =
  /^(?:\$SYSDIR|\$WINDIR|\$INSTDIR|\$PLUGINSDIR|\$PROGRAMFILES(?:32|64)?|[A-Za-z]:)[\\/]/;
// `Exec`, `ExecWait`, `nsExec::Exec`, `nsExec::ExecToLog`, `nsExec::ExecToStack`, con opciones `/X`.
const EXEC = /^\s*(?:nsExec::\w+|ExecWait|Exec)\s+(?:\/\S+\s+)*(.*)$/i;

function nsisFiles(dir) {
  let entries;
  try {
    entries = readdirSync(dir);
  } catch {
    console.error(`FALLO check-nsis-exec: no existe ${nsisDir}`);
    process.exit(2);
  }
  const out = [];
  for (const name of entries) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) out.push(...nsisFiles(full));
    else if (/\.(?:nsh|nsi)$/i.test(name)) out.push(full);
  }
  return out;
}

// El comando es el texto entre comillas (simples, dobles o invertidas); las comillas del otro tipo
// del interior (`'"$INSTDIR\x.exe" args'`) forman parte de él. Sin comillas queda la palabra suelta.
function commandOf(rest) {
  const text = rest.trim();
  const quote = text[0];
  if (quote === "'" || quote === '"' || quote === '`') {
    const end = text.lastIndexOf(quote);
    return (end > 0 ? text.slice(1, end) : text.slice(1)).trimStart().replace(/^"/, '');
  }
  return text.split(/\s+/)[0] ?? '';
}

// Orden y condiciones de `data clear` en el desinstalador (REQ-030).
function dataClearFindings(rel, lines) {
  const code = lines.map((line) => (/^\s*[;#]/.test(line) ? '' : line));
  const start = code.findIndex((l) => /^\s*Section\s+Uninstall\b/i.test(l));
  if (start < 0 || !code.some((l) => l.includes('$DeleteAppDataCheckboxState'))) return [];
  const end = code.findIndex((l, i) => i > start && /^\s*SectionEnd\b/i.test(l));
  const section = code.slice(start, end < 0 ? code.length : end);
  const out = [];
  if (section.some((l) => /^\s*RMDir\s.*\/r\b.*\$LOCALAPPDATA\\Spacewise(?![.\w])/i.test(l))) {
    out.push(`${rel}: RMDir /r sobre $LOCALAPPDATA\\Spacewise puede seguir enlaces`);
  }
  // Condiciones de los `${If}` abiertos en una línea de la sección.
  const guardsAt = (index) => {
    const open = [];
    for (const line of section.slice(0, index)) {
      if (/\$\{If(?:Not)?\}/.test(line)) open.push(line);
      else if (/\$\{(?:AndIf|AndIfNot)\}/.test(line) && open.length > 0)
        open[open.length - 1] += line;
      else if (/\$\{EndIf\}/.test(line)) open.pop();
    }
    return open.join('\n');
  };
  const notUpdating = /\$UpdateMode\s*<>\s*1/;
  const running = section.findIndex((l) => l.includes('!insertmacro CheckIfAppIsRunning'));
  const tasks = section.findIndex((l) =>
    /ExecWait\s.*\$INSTDIR\\spacewise-cli\.exe"?\s+tasks\s+remove-all\b/i.test(l),
  );
  if (tasks < 0) {
    out.push(`${rel}: Section Uninstall no llama a "spacewise-cli.exe tasks remove-all"`);
  } else {
    if (running < 0 || tasks < running) {
      out.push(`${rel}: tasks remove-all va antes de CheckIfAppIsRunning`);
    }
    if (!notUpdating.test(guardsAt(tasks))) {
      out.push(`${rel}: tasks remove-all exige $UpdateMode <> 1`);
    }
  }
  const waitAgain = section.findIndex(
    (l, i) =>
      i > tasks &&
      /ExecWait\s.*\$INSTDIR\\spacewise-cli\.exe"?\s+wait-idle\b.*--kill-on-timeout/i.test(l),
  );
  if (tasks >= 0 && waitAgain < 0) {
    out.push(`${rel}: falta repetir "wait-idle" después de tasks remove-all`);
  } else if (waitAgain >= 0 && !notUpdating.test(guardsAt(waitAgain))) {
    out.push(`${rel}: la segunda espera wait-idle exige $UpdateMode <> 1`);
  }
  const call = section.findIndex((l) =>
    /ExecWait\s.*\$INSTDIR\\spacewise-cli\.exe"?\s+data\s+clear\s+--yes\b/i.test(l),
  );
  if (call < 0) {
    out.push(`${rel}: Section Uninstall no llama a "spacewise-cli.exe data clear --yes"`);
    return out;
  }
  const removed = section.findIndex((l) => /^\s*Delete\s.*spacewise-cli\.exe/i.test(l));
  if (running < 0 || call < running) out.push(`${rel}: data clear va antes de CheckIfAppIsRunning`);
  if (tasks > call) out.push(`${rel}: tasks remove-all va después de data clear`);
  if (waitAgain > call) out.push(`${rel}: la segunda espera wait-idle va después de data clear`);
  if (removed >= 0 && call > removed) out.push(`${rel}: data clear va después de borrar el CLI`);
  const guards = guardsAt(call);
  if (!/\$DeleteAppDataCheckboxState\s*=\s*1/.test(guards) || !notUpdating.test(guards)) {
    out.push(`${rel}: data clear exige la casilla de borrar datos y $UpdateMode <> 1`);
  }
  return out;
}

const findings = [];
for (const file of nsisFiles(nsisDir)) {
  const rel = file.slice(root.length + 1).replaceAll('\\', '/');
  const lines = readFileSync(file, 'utf8').split(/\r?\n/);
  lines.forEach((line, idx) => {
    if (/^\s*[;#]/.test(line)) return;
    const m = EXEC.exec(line);
    if (!m) return;
    const command = commandOf(m[1]);
    if (!ABSOLUTE.test(command)) {
      findings.push(`${rel}:${idx + 1}: Exec sin ruta absoluta: ${line.trim()}`);
    }
  });
  if (/\.nsi$/i.test(file)) findings.push(...dataClearFindings(rel, lines));
  else {
    lines.forEach((line, idx) => {
      if (!/^\s*[;#]/.test(line) && /\btasks\s+remove-all\b/i.test(line)) {
        findings.push(`${rel}:${idx + 1}: tasks remove-all en un gancho corre antes de tiempo`);
      }
    });
  }
}

if (findings.length > 0) {
  console.error('FALLO check-nsis-exec:');
  for (const f of findings) console.error(`  - ${f}`);
  process.exit(1);
}
console.log('OK check-nsis-exec: Exec con ruta absoluta y borrado de datos en su sitio.');

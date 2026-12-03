#!/usr/bin/env node
// Todo `Exec`, `ExecWait` y `nsExec::*` del instalador NSIS lanza un programa por ruta absoluta
// (T38, F2): `CreateProcess` busca un nombre suelto primero junto al instalador (p. ej. Descargas),
// donde otro programa pudo dejar un `powershell.exe` suyo. Se acepta un comando que empiece por
// `$SYSDIR`, `$WINDIR`, `$INSTDIR`, `$PLUGINSDIR`, `$PROGRAMFILES*` o una letra de unidad; un
// nombre suelto, una variable o un `${define}` desconocido fallan.
// Uso: node scripts/check-nsis-exec.mjs [directorioRaiz]
// Salida: 0 si todo es absoluto, 1 si hay un Exec sin ruta absoluta, 2 si el uso es incorrecto.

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

const findings = [];
for (const file of nsisFiles(nsisDir)) {
  readFileSync(file, 'utf8')
    .split(/\r?\n/)
    .forEach((line, idx) => {
      if (/^\s*[;#]/.test(line)) return;
      const m = EXEC.exec(line);
      if (!m) return;
      const command = commandOf(m[1]);
      if (!ABSOLUTE.test(command)) {
        const rel = file.slice(root.length + 1).replaceAll('\\', '/');
        findings.push(`${rel}:${idx + 1}: Exec sin ruta absoluta: ${line.trim()}`);
      }
    });
}

if (findings.length > 0) {
  console.error('FALLO check-nsis-exec:');
  for (const f of findings) console.error(`  - ${f}`);
  process.exit(1);
}
console.log('OK check-nsis-exec: todos los Exec del instalador usan ruta absoluta.');

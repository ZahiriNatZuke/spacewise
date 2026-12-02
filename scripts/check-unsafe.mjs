#!/usr/bin/env node
// Cero `unsafe` fuera de los módulos ffi (REQ-061). Un fichero es "ffi" si está en un directorio
// llamado `ffi` o se llama `ffi.rs`. Se ignoran comentarios y literales de cadena (análisis simple
// por expresiones regulares: suficiente para este repo, no sustituye a clippy ni a revisión).
// Uso: node scripts/check-unsafe.mjs [directorioRaiz]
// Salida: 0 si no hay `unsafe` fuera de ffi, 1 si lo hay, 2 si el uso es incorrecto.

import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const SKIP_DIRS = new Set(['node_modules', 'target', '.git', 'dist', 'gen']);

function walk(dir, rel) {
  const out = [];
  for (const e of readdirSync(join(dir, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (e.isDirectory()) {
      if (!SKIP_DIRS.has(e.name)) out.push(...walk(dir, r));
    } else if (e.isFile()) {
      out.push(r);
    }
  }
  return out;
}

function listFiles(dir) {
  let names;
  try {
    names = execFileSync('git', ['-C', dir, 'ls-files', '-co', '--exclude-standard', '-z'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    })
      .split('\0')
      .filter(Boolean);
  } catch {
    names = walk(dir, '');
  }
  return (
    names
      .map((p) => p.replaceAll('\\', '/'))
      .filter((p) => !p.startsWith('scripts/fixtures/'))
      // Ejecutables auxiliares de test (p. ej. el `fake-tool` de T16): programas aparte que solo se
      // compilan en los tests y no forman parte del producto, así que REQ-061 no los alcanza.
      .filter((p) => !/^crates\/[^/]+\/tests\/fixtures\//.test(p))
  );
}

function isFfi(path) {
  const parts = path.split('/');
  return parts.slice(0, -1).includes('ffi') || parts.at(-1) === 'ffi.rs';
}

// Quita comentarios de bloque, de línea y literales de cadena, conservando el número de líneas.
function stripCode(src) {
  return src
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))
    .replace(/\/\/[^\n]*/g, '')
    .replace(/"(?:[^"\\\n]|\\.)*"/g, (m) => m.replace(/[^\n]/g, ' '));
}

const findings = [];
const rustFiles = listFiles(root).filter((p) => p.endsWith('.rs'));

for (const file of rustFiles) {
  if (isFfi(file)) continue;
  const code = stripCode(readFileSync(join(root, file), 'utf8'));
  code.split('\n').forEach((line, idx) => {
    if (/\bunsafe\b/.test(line)) {
      findings.push(`${file}:${idx + 1}: "unsafe" fuera de un módulo ffi`);
    }
  });
}

if (findings.length > 0) {
  console.error('FALLO check-unsafe:');
  for (const f of findings) console.error(`  - ${f}`);
  process.exit(1);
}
console.log(
  `OK check-unsafe: ${rustFiles.length} ficheros Rust revisados, ningún unsafe fuera de ffi.`,
);

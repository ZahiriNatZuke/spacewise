#!/usr/bin/env node
// Comprueba versiones exactas (REQ-047):
//  - package.json: ninguna dependencia con rango (^, ~, *, >=, latest, git, file, ...).
//  - Cargo.toml: cada entrada de [workspace.dependencies] con versión debe empezar por "=".
// Uso: node scripts/check-exact-versions.mjs [directorioRaiz]
// Salida: 0 si todo cumple, 1 si hay incumplimientos, 2 si el uso es incorrecto.

import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const SKIP_DIRS = new Set(['node_modules', 'target', '.git', 'dist', 'gen']);
const DEP_SECTIONS = [
  'dependencies',
  'devDependencies',
  'optionalDependencies',
  'peerDependencies',
];
const EXACT_NPM = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const EXACT_CARGO = /^=\s*\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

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

// Ficheros versionados o listos para versionar (sin ignorados); si no hay git, recorrido de disco.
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
  return names
    .map((p) => p.replaceAll('\\', '/'))
    .filter((p) => !p.startsWith('scripts/fixtures/'));
}

const failures = [];

for (const file of listFiles(root).filter(
  (p) => p === 'package.json' || p.endsWith('/package.json'),
)) {
  let json;
  try {
    json = JSON.parse(readFileSync(join(root, file), 'utf8'));
  } catch (err) {
    failures.push(`${file}: JSON no válido (${err.message})`);
    continue;
  }
  for (const section of DEP_SECTIONS) {
    for (const [name, spec] of Object.entries(json[section] ?? {})) {
      if (typeof spec !== 'string' || !EXACT_NPM.test(spec)) {
        failures.push(`${file}: ${section}.${name} = "${spec}" no es una versión exacta`);
      }
    }
  }
}

const cargoFile = 'Cargo.toml';
let cargoText = null;
try {
  cargoText = readFileSync(join(root, cargoFile), 'utf8');
} catch {
  // Sin Cargo.toml en la raíz no hay nada que comprobar en Cargo.
}

if (cargoText !== null) {
  let inSection = false;
  cargoText.split(/\r?\n/).forEach((raw, idx) => {
    const line = raw.trim();
    if (line.startsWith('[')) {
      inSection = line === '[workspace.dependencies]';
      return;
    }
    if (!inSection || line === '' || line.startsWith('#')) return;
    const m = /^([A-Za-z0-9_-]+)\s*=\s*(.+)$/.exec(line);
    if (!m) return;
    const [, name, value] = m;
    const where = `${cargoFile}:${idx + 1}: ${name}`;
    if (value.startsWith('"')) {
      const version = /^"([^"]*)"/.exec(value)?.[1] ?? '';
      if (!EXACT_CARGO.test(version)) failures.push(`${where} = "${version}" no es "=x.y.z"`);
      return;
    }
    if (value.startsWith('{')) {
      if (/\bpath\s*=/.test(value)) return; // dependencia de ruta del propio workspace
      if (/\bgit\s*=/.test(value)) {
        failures.push(`${where} usa git, solo se admite crates.io`);
        return;
      }
      const version = /\bversion\s*=\s*"([^"]*)"/.exec(value)?.[1];
      if (version === undefined || !EXACT_CARGO.test(version)) {
        failures.push(`${where} sin versión exacta "=x.y.z" (${version ?? 'falta version'})`);
      }
      return;
    }
    failures.push(`${where} formato no reconocido: ${value}`);
  });
}

if (failures.length > 0) {
  console.error('FALLO check-exact-versions:');
  for (const f of failures) console.error(`  - ${f}`);
  process.exit(1);
}
console.log('OK check-exact-versions: todas las dependencias tienen versión exacta.');

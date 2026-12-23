#!/usr/bin/env node
// Comprueba versiones exactas (REQ-047):
//  - package.json: ninguna dependencia con rango (^, ~, *, >=, latest, git, file, ...).
//  - Cargo.toml (todos, no solo el raíz): cada dependencia con versión debe empezar por "=", en
//    cualquier tabla de dependencias, también las de `target` y las escritas como `[dependencies.x]`.
// Uso: node scripts/check-exact-versions.mjs [directorioRaiz]
// Salida: 0 si todo cumple, 1 si hay incumplimientos, 2 si el uso es incorrecto.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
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

// `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, `[workspace.dependencies]`, their
// `[target.<cfg>.…]` forms and the one-dependency tables `[dependencies.<name>]`.
const CARGO_TABLE =
  /^\[(?:workspace\.|target\.(?:'[^']*'|"[^"]*"|[\w-]+)\.)?(?:dev-|build-)?dependencies(?:\.([A-Za-z0-9_-]+))?\]$/;

// The lines of a manifest, with a value that spans several lines (open `{` or `[`) joined.
function cargoLines(text) {
  const out = [];
  let pending = null;
  let depth = 0;
  text.split(/\r?\n/).forEach((raw, idx) => {
    const line = raw.trim();
    if (line === '' || line.startsWith('#')) return;
    const bare = line.replace(/"[^"]*"|'[^']*'/g, '""').replace(/#.*$/, '');
    if (pending === null) pending = { line, n: idx + 1 };
    else pending.line += ` ${line}`;
    depth += (bare.match(/[{[]/g)?.length ?? 0) - (bare.match(/[}\]]/g)?.length ?? 0);
    if (depth <= 0) {
      out.push(pending);
      pending = null;
      depth = 0;
    }
  });
  if (pending !== null) out.push(pending);
  return out;
}

// One dependency, written inline (`value`) or key by key (`keys`, from a table or dotted keys).
function checkCargoDependency(where, { value, keys }) {
  if (value?.startsWith('"')) {
    const version = /^"([^"]*)"/.exec(value)?.[1] ?? '';
    if (!EXACT_CARGO.test(version)) failures.push(`${where} = "${version}" no es "=x.y.z"`);
    return;
  }
  if (value !== undefined && !value.startsWith('{')) {
    failures.push(`${where} formato no reconocido: ${value}`);
    return;
  }
  const has = (key) =>
    value === undefined ? keys.has(key) : new RegExp(`\\b${key}\\s*=`).test(value);
  if (has('git')) {
    failures.push(`${where} usa git, solo se admite crates.io`);
    return;
  }
  // A path of the workspace, or the entry of [workspace.dependencies], which is checked itself.
  if (has('path') || has('workspace')) return;
  const version =
    value === undefined
      ? /^"([^"]*)"/.exec(keys.get('version') ?? '')?.[1]
      : /\bversion\s*=\s*"([^"]*)"/.exec(value)?.[1];
  if (version === undefined || !EXACT_CARGO.test(version)) {
    failures.push(`${where} sin versión exacta "=x.y.z" (${version ?? 'falta version'})`);
  }
}

for (const file of listFiles(root).filter((p) => p === 'Cargo.toml' || p.endsWith('/Cargo.toml'))) {
  const dependencies = new Map(); // «table name» -> { where, value?, keys }
  let table = null; // { header, name? } while inside a dependency table
  for (const { line, n } of cargoLines(readFileSync(join(root, file), 'utf8'))) {
    if (line.startsWith('[')) {
      const header = line.replace(/\s*#.*$/, '');
      const m = CARGO_TABLE.exec(header);
      table = m ? { header, name: m[1] } : null;
      continue;
    }
    if (table === null) continue;
    const m = /^([A-Za-z0-9_-]+)(?:\.([A-Za-z0-9_-]+))?\s*=\s*(.+)$/.exec(line);
    if (!m) continue;
    const [, first, second, value] = m;
    const name = table.name ?? first;
    const id = `${table.header} ${name}`;
    const entry = dependencies.get(id) ?? { where: `${file}:${n}: ${name}`, keys: new Map() };
    dependencies.set(id, entry);
    if (table.name) entry.keys.set(first, value);
    else if (second) entry.keys.set(second, value);
    else entry.value = value;
  }
  for (const entry of dependencies.values()) checkCargoDependency(entry.where, entry);
}

// The version of the app is the same everywhere it is written (REQ-011 of 0.7).
const VERSION_PLACES = [
  ['package.json', /^ {2}"version": "([^"]+)"/m],
  ['Cargo.toml', /^\[workspace\.package\][^[]*?^version = "([^"]+)"/ms],
  ['src-tauri/tauri.conf.json', /^ {2}"version": "([^"]+)"/m],
  ['CHANGELOG.md', /^## \[(\d[^\]]*)\]/m],
  ['README.md', /Spacewise is at version (\d+\.\d+\.\d+)/],
  ['README.es.md', /Spacewise está en la versión (\d+\.\d+\.\d+)/],
];
// The project itself has to have them all.
const full = existsSync(join(root, 'src-tauri', 'tauri.conf.json'));
const versions = [];
for (const [file, pattern] of VERSION_PLACES) {
  let text;
  try {
    text = readFileSync(join(root, file), 'utf8').replaceAll('\r\n', '\n');
  } catch {
    if (full) failures.push(`${file}: no está, y lleva la versión de la app`);
    continue; // A fixture does not have every file.
  }
  const found = pattern.exec(text)?.[1];
  if (found !== undefined) versions.push([file, found]);
  else if (full) failures.push(`${file}: no se encuentra la versión de la app`);
}
if (new Set(versions.map(([, version]) => version)).size > 1) {
  failures.push(`versión distinta: ${versions.map((pair) => pair.join(' ')).join(', ')}`);
}

if (failures.length > 0) {
  console.error('FALLO check-exact-versions:');
  for (const f of failures) console.error(`  - ${f}`);
  process.exit(1);
}
console.log('OK check-exact-versions: todas las dependencias tienen versión exacta.');

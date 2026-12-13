#!/usr/bin/env node
// Evita que `target/` crezca sin fin: cargo nunca borra las variantes viejas (cada cambio de
// dependencias, opciones o código deja otra copia) y `tauri build` conserva el instalador de cada
// versión. cargo-sweep 0.8.0 no sirve aquí: busca `.fingerprint`, y este cargo guarda cada variante
// en `build/<paquete>/<hash>`.
//
// 1. Borra los instaladores y zips de versiones distintas de la actual en target/release/bundle.
// 2. Si `target/` pasa del tope, libera por pasos hasta bajar de él: compilación incremental,
//    crates del propio repo y, si no alcanza, todo. Lo borrado se recompila solo.
//
// Uso: node scripts/clean-target.mjs [--max-gb N] [--old-installers] [--dry-run]
//   --max-gb N         tope en GB (por defecto 15)
//   --old-installers   solo el paso 1 (lo usa `tauri build`)
//   --dry-run          dice qué haría, sin borrar
// Salida: 0 si terminó o no había nada que hacer, 1 si algo falló, 2 si el uso es incorrecto.

import { spawnSync } from 'node:child_process';
import { lstatSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const GB = 1024 ** 3;

/** Entradas de una carpeta; vacío si no existe. */
function entries(dir) {
  try {
    return readdirSync(dir, { withFileTypes: true });
  } catch (e) {
    if (e.code === 'ENOENT') return [];
    throw e;
  }
}

/** Bytes de una carpeta: cada hardlink cuenta una vez y no se siguen enlaces. */
export function folderSize(dir) {
  const seen = new Set();
  const pending = [dir];
  let total = 0;
  while (pending.length > 0) {
    const current = pending.pop();
    for (const e of entries(current)) {
      const path = join(current, e.name);
      if (e.isDirectory()) {
        pending.push(path);
      } else if (e.isFile()) {
        const s = lstatSync(path, { bigint: true, throwIfNoEntry: false });
        if (!s) continue;
        if (s.nlink > 1n) {
          const id = `${s.dev}:${s.ino}`;
          if (seen.has(id)) continue;
          seen.add(id);
        }
        total += Number(s.size);
      }
    }
  }
  return total;
}

/** Instaladores, zips y firmas de `target/release/bundle` que no son de `version`. */
export function oldInstallers(target, version) {
  const bundle = join(target, 'release', 'bundle');
  return entries(bundle)
    .filter((kind) => kind.isDirectory())
    .flatMap((kind) =>
      entries(join(bundle, kind.name))
        .filter((f) => {
          const found = /^Spacewise[_-](\d+\.\d+\.\d+)[_-]/.exec(f.name);
          return f.isFile() && found !== null && found[1] !== version;
        })
        .map((f) => join(bundle, kind.name, f.name)),
    );
}

/** Carpetas de compilación incremental de cada perfil. */
export function incrementalFolders(target) {
  return entries(target)
    .filter((profile) => profile.isDirectory())
    .flatMap((profile) =>
      entries(join(target, profile.name))
        .filter((e) => e.isDirectory() && e.name === 'incremental')
        .map((e) => join(target, profile.name, e.name)),
    );
}

/** `true` si hay una compilación en marcha (en esta u otra carpeta: ante la duda, no se toca). */
function cargoRunning() {
  if (process.platform !== 'win32') return false;
  const r = spawnSync('tasklist', ['/FO', 'CSV', '/NH'], { encoding: 'utf8', windowsHide: true });
  if (r.status !== 0) throw new Error('no se pudo leer la lista de procesos');
  return /^"(cargo|rustc|clippy-driver|link)\.exe"/im.test(r.stdout);
}

function cargoClean(root, args) {
  const r = spawnSync('cargo', ['clean', '--quiet', ...args], {
    cwd: root,
    stdio: 'inherit',
    windowsHide: true,
  });
  if (r.status !== 0) throw new Error(`cargo clean ${args.join(' ')} falló`);
}

function main() {
  let options;
  let maxGb;
  try {
    options = parseArgs({
      options: {
        'max-gb': { type: 'string', default: '15' },
        'old-installers': { type: 'boolean', default: false },
        'dry-run': { type: 'boolean', default: false },
      },
    }).values;
    maxGb = Number(options['max-gb']);
    if (!Number.isFinite(maxGb) || maxGb <= 0) throw new Error('--max-gb debe ser mayor que 0');
  } catch (e) {
    console.error(`Uso incorrecto: ${e.message}`);
    return 2;
  }
  const dryRun = options['dry-run'];
  const root = join(import.meta.dirname, '..');
  const target = join(root, 'target');
  const info = lstatSync(target, { throwIfNoEntry: false });
  if (!info) {
    console.log('No hay target/: nada que limpiar.');
    return 0;
  }
  if (!info.isDirectory()) {
    console.error('target/ es un enlace: no se toca.');
    return 1;
  }

  const { version } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  for (const file of oldInstallers(target, version)) {
    console.log(`${dryRun ? 'Se borraría' : 'Borrado'}: ${file}`);
    if (!dryRun) rmSync(file, { force: true });
  }
  if (options['old-installers']) return 0;

  const gb = (bytes) => `${(bytes / GB).toFixed(1)} GB`;
  let size = folderSize(target);
  console.log(`target/ ocupa ${gb(size)} (tope: ${maxGb} GB).`);
  if (size <= maxGb * GB) return 0;
  if (dryRun) {
    console.log('Pasa del tope: se limpiaría por pasos hasta bajar de él.');
    return 0;
  }
  if (cargoRunning()) {
    console.log('Hay una compilación en marcha: se deja para la próxima vez.');
    return 0;
  }

  const steps = [
    [
      'compilación incremental',
      () => {
        for (const dir of incrementalFolders(target)) rmSync(dir, { recursive: true, force: true });
      },
    ],
    ['crates del repo', () => cargoClean(root, ['--workspace'])],
    ['todo', () => cargoClean(root, [])],
  ];
  for (const [label, run] of steps) {
    run();
    size = folderSize(target);
    console.log(`Limpieza (${label}): queda en ${gb(size)}.`);
    if (size <= maxGb * GB) break;
  }
  return 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    process.exitCode = main();
  } catch (e) {
    console.error(`No se pudo limpiar target/: ${e.message}`);
    process.exitCode = 1;
  }
}

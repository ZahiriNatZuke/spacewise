#!/usr/bin/env node
// Genera la tabla de hashes conocidos de herramientas externas (REQ-074, REQ-075, T41).
// - Solo descarga las versiones fijadas en `versions.json` (nunca «la última»), por HTTPS y solo
//   desde los orígenes de `lib.mjs`.
// - Verifica cada descarga contra la integridad fijada (sha512 del registro npm, sha256 de PyPI o de
//   la release oficial) y, en las releases con fichero `.sha256` publicado, contra ese fichero.
// - Todo se procesa en memoria: no escribe lo descargado a disco ni lo ejecuta.
// - Paquete completo: lista ordenada de rutas con el SHA-256 de cada fichero, internada.
// Uso: node scripts/known-tools/update.mjs [--check] [--versions <fichero>] [--out <fichero>]
//      [--test-origin <origen http de un registro simulado>]
// Salida: 0 si va bien, 1 si falla (o si --check ve diferencias), 2 si el uso es incorrecto.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  buildTable,
  download,
  fail,
  stats,
  readTgz,
  readZip,
  serializeTable,
  verifyIntegrity,
} from './lib.mjs';

const HERE = import.meta.dirname;
const DEFAULT_VERSIONS = join(HERE, 'versions.json');
const DEFAULT_OUT = resolve(HERE, '..', '..', 'crates', 'cleaner', 'data', 'known-tools.json');

function parseArgs(argv) {
  const opts = {
    check: false,
    versions: DEFAULT_VERSIONS,
    out: DEFAULT_OUT,
    testOrigin: undefined,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--check') opts.check = true;
    else if (a === '--versions') opts.versions = resolve(argv[++i] ?? '');
    else if (a === '--out') opts.out = resolve(argv[++i] ?? '');
    else if (a === '--test-origin') opts.testOrigin = argv[++i];
    else return null;
  }
  return opts;
}

export function loadVersions(path) {
  const data = JSON.parse(readFileSync(path, 'utf8'));
  if (data.schema !== 1 || !Array.isArray(data.sources) || !Array.isArray(data.entries)) {
    fail(`${path}: formato de versions.json no válido`);
  }
  const sources = new Map(data.sources.map((s) => [s.id, s]));
  for (const e of data.entries) {
    if (!sources.has(e.source)) fail(`entrada con fuente desconocida: ${e.source}`);
    if (!/^\d+(\.\d+)*$/.test(e.version)) fail(`versión no válida: ${e.version}`);
  }
  return { sources, entries: data.entries };
}

function checkPrimaryUrl(source, entry, testOrigin) {
  if (testOrigin && entry.url.startsWith(`${testOrigin}/`)) return;
  const prefix = {
    npm: 'https://registry.npmjs.org/',
    pypi: 'https://files.pythonhosted.org/',
    github: `https://github.com/${source.repo}/releases/download/`,
  }[source.kind];
  if (!prefix || !entry.url.startsWith(prefix)) {
    fail(`${source.id} ${entry.version}: la URL no está bajo el origen oficial (${prefix})`);
  }
}

async function fetchPackage(source, entry, testOrigin) {
  const what = `${source.id} ${entry.version}`;
  checkPrimaryUrl(source, entry, testOrigin);
  const buf = await download(entry.url, { testOrigin });
  verifyIntegrity(buf, entry.integrity, what);
  if (source.kind === 'github' && source.checksumAsset) {
    const text = (await download(`${entry.url}${source.checksumAsset}`, { testOrigin })).toString(
      'utf8',
    );
    const published = /^([0-9a-f]{64})\b/.exec(text.trim())?.[1];
    if (!published || `sha256:${published}` !== entry.integrity) {
      fail(
        `${what}: el checksum publicado (${source.checksumAsset}) no cuadra con la integridad fijada`,
      );
    }
  }
  const files = source.kind === 'npm' ? readTgz(buf, what) : readZip(buf, what);
  return {
    tool: source.tool,
    version: entry.version,
    source: source.id,
    integrity: entry.integrity,
    files,
  };
}

export async function generate({ versionsPath, testOrigin }) {
  const { sources, entries } = loadVersions(versionsPath);
  const packages = [];
  let bytes = 0;
  for (const entry of entries) {
    const pkg = await fetchPackage(sources.get(entry.source), entry, testOrigin);
    bytes += pkg.files.reduce((n, f) => n + f.data.length, 0);
    packages.push(pkg);
    console.error(`ok ${pkg.source} ${pkg.version} (${pkg.files.length} ficheros)`);
  }
  return { text: serializeTable(buildTable(packages)), packages: packages.length, bytes };
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!opts) {
    console.error(
      'Uso: node update.mjs [--check] [--versions fichero] [--out fichero] [--test-origin origen]',
    );
    process.exit(2);
  }
  const { text, packages } = await generate({
    versionsPath: opts.versions,
    testOrigin: opts.testOrigin,
  });
  if (opts.check) {
    let current;
    try {
      current = readFileSync(opts.out);
    } catch {
      fail(`no se puede leer la tabla versionada: ${opts.out}`);
    }
    if (!current.equals(Buffer.from(text, 'utf8'))) {
      fail(`la tabla versionada (${opts.out}) no es idéntica a la regenerada`);
    }
    console.log(
      `OK --check: ${packages} paquetes, tabla idéntica (${text.length} bytes; ${stats.downloadedBytes} bytes descargados)`,
    );
    return;
  }
  const tmp = `${opts.out}.tmp`;
  writeFileSync(tmp, text);
  renameSync(tmp, opts.out);
  console.log(
    `Escrita ${opts.out}: ${packages} paquetes, ${text.length} bytes (${stats.downloadedBytes} bytes descargados)`,
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((err) => {
    console.error(`FALLO update.mjs: ${err.message}`);
    process.exit(1);
  });
}

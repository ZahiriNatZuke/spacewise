#!/usr/bin/env node
// Genera la tabla de hashes conocidos de herramientas externas (REQ-074, REQ-075, T41).
// - Solo descarga las versiones fijadas en `versions.json` (nunca «la última»), por HTTPS y solo
//   desde los orígenes de `lib.mjs`.
// - El `npm` del zip oficial de Node se guarda como la herramienta `npm-node` (variante del `npm`).
// - Verifica cada descarga contra la integridad fijada (sha512 del registro npm, sha256 de PyPI o de
//   la release oficial) y, en las releases con fichero `.sha256` publicado, contra ese fichero.
// - Todo se procesa en memoria: no escribe lo descargado a disco ni lo ejecuta.
// - Paquete completo: lista ordenada de rutas con el SHA-256 de cada fichero, internada.
// Uso: node scripts/known-tools/update.mjs [--check] [--versions <fichero>] [--out <fichero>]
//      [--test-origin <origen http de un registro simulado>] [--node-keys <claves .asc de prueba>]
// Salida: 0 si va bien, 1 si falla (o si --check ve diferencias), 2 si el uso es incorrecto.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import {
  buildTable,
  compareBytes,
  download,
  fail,
  isDay,
  shasumOf,
  unpairedNpm,
  stats,
  readTgz,
  readZip,
  serializeTable,
  sha256Hex,
  verifyIntegrity,
} from './lib.mjs';
import { DEFAULT_KEYS, verifyShasumsSignature } from './verify-shasums.mjs';

const HERE = import.meta.dirname;
const DEFAULT_VERSIONS = join(HERE, 'versions.json');
const DEFAULT_OUT = resolve(HERE, '..', '..', 'crates', 'cleaner', 'data', 'known-tools.json');

function parseArgs(argv) {
  const opts = {
    check: false,
    versions: DEFAULT_VERSIONS,
    out: DEFAULT_OUT,
    testOrigin: undefined,
    nodeKeys: DEFAULT_KEYS,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--check') opts.check = true;
    else if (a === '--versions') opts.versions = resolve(argv[++i] ?? '');
    else if (a === '--out') opts.out = resolve(argv[++i] ?? '');
    else if (a === '--test-origin') opts.testOrigin = argv[++i];
    else if (a === '--node-keys') opts.nodeKeys = resolve(argv[++i] ?? '');
    else return null;
  }
  return opts;
}

export function loadVersions(path) {
  const data = JSON.parse(readFileSync(path, 'utf8'));
  if (data.schema !== 1 || !Array.isArray(data.sources) || !Array.isArray(data.entries)) {
    fail(`${path}: formato de versions.json no válido`);
  }
  for (const s of data.sources) {
    if (!Number.isInteger(s.max) || s.max < 1) fail(`${s.id}: \`max\` debe ser un entero desde 1`);
    // The retirement rule groups by branch: all of a source must have the same number of segments.
    const lengths = new Set((s.branches ?? []).map((b) => b.split('.').length));
    if (lengths.size !== 1) fail(`${s.id}: \`branches\` vacía o con ramas de distinta longitud`);
  }
  const sources = new Map(data.sources.map((s) => [s.id, s]));
  const seen = new Set();
  for (const e of data.entries) {
    if (!sources.has(e.source)) fail(`entrada con fuente desconocida: ${e.source}`);
    if (!/^\d+(\.\d+)*$/.test(e.version)) fail(`versión no válida: ${e.version}`);
    const id = `${e.source} ${e.version}`;
    if (seen.has(id)) fail(`entrada repetida: ${id}`);
    seen.add(id);
    if (!isDay(e.published))
      fail(`${e.source} ${e.version}: falta \`published\` o no es un día real`);
    if (sources.get(e.source).kind === 'node-zip' && !/^\d+\.\d+\.\d+$/.test(e.npm ?? '')) {
      fail(`${e.source} ${e.version}: falta \`npm\`, la versión de npm que trae el zip`);
    }
  }
  return { sources, entries: data.entries };
}

/** The proposal completes the pairs; a list that reaches the generator must have them all. */
function checkPairs(sources, entries) {
  const [version] = unpairedNpm([...sources.values()], entries);
  if (version) fail(`npm ${version} viene con un Node de la lista y falta el del registro`);
}

function checkPrimaryUrl(source, entry, testOrigin) {
  if (testOrigin && entry.url.startsWith(`${testOrigin}/`)) return;
  const prefix = {
    npm: 'https://registry.npmjs.org/',
    pypi: 'https://files.pythonhosted.org/',
    github: `https://github.com/${source.repo}/releases/download/`,
    'node-zip': 'https://nodejs.org/dist/',
  }[source.kind];
  if (!prefix || !entry.url.startsWith(prefix)) {
    fail(`${source.id} ${entry.version}: la URL no está bajo el origen oficial (${prefix})`);
  }
}

/**
 * El `npm` que trae el zip oficial de Node (variante `npm-node`): el zip se descarga, su SHA-256
 * se comprueba contra la integridad fijada Y contra el `SHASUMS256.txt` de la misma release, cuya
 * firma GPG (`SHASUMS256.txt.sig`) se verifica antes con las claves de los publicadores fijadas en
 * `node-release-keys.asc` (T40), ANTES de leer ningún fichero; nada se escribe a disco ni se ejecuta. Solo se queda con
 * `node_modules/npm/` y la versión de la tabla es la de su `package.json`.
 */
async function fetchNodeZipNpm(source, entry, testOrigin, nodeKeys) {
  const what = `${source.id} ${entry.version}`;
  const zipName = `node-v${entry.version}-win-x64.zip`;
  const dir = `/dist/v${entry.version}/`;
  if (new URL(entry.url).pathname !== `${dir}${zipName}`) {
    fail(`${what}: la URL no es el zip de win-x64 de esa versión de Node`);
  }
  const buf = await download(entry.url, { testOrigin });
  verifyIntegrity(buf, entry.integrity, what);
  const sums = await download(new URL('SHASUMS256.txt', entry.url).href, { testOrigin });
  const sig = await download(new URL('SHASUMS256.txt.sig', entry.url).href, { testOrigin });
  verifyShasumsSignature(sums, sig, { keysFile: nodeKeys, what });
  if (`sha256:${shasumOf(sums.toString('utf8'), zipName, what)}` !== entry.integrity) {
    fail(`${what}: SHASUMS256.txt no cuadra con la integridad fijada`);
  }
  const root = `node-v${entry.version}-win-x64/node_modules/npm/`;
  const files = readZip(buf, what)
    .filter((f) => f.path.startsWith(root))
    .map((f) => ({ path: f.path.slice(root.length), data: f.data }));
  const pkg = files.find((f) => f.path === 'package.json');
  if (!pkg) fail(`${what}: el zip no trae node_modules/npm/package.json`);
  const npmVersion = JSON.parse(pkg.data.toString('utf8')).version;
  if (typeof npmVersion !== 'string' || !/^\d+\.\d+\.\d+$/.test(npmVersion)) {
    fail(`${what}: versión de npm no válida en el zip`);
  }
  if (npmVersion !== entry.npm) {
    fail(`${what}: el zip trae npm ${npmVersion} y la lista dice ${entry.npm}`);
  }
  return {
    tool: source.tool,
    version: npmVersion,
    source: source.id,
    integrity: entry.integrity,
    files,
  };
}

async function fetchPackage(source, entry, testOrigin, nodeKeys) {
  const what = `${source.id} ${entry.version}`;
  checkPrimaryUrl(source, entry, testOrigin);
  if (source.kind === 'node-zip') return fetchNodeZipNpm(source, entry, testOrigin, nodeKeys);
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

export async function generate({ versionsPath, testOrigin, nodeKeys = DEFAULT_KEYS }) {
  const { sources, entries } = loadVersions(versionsPath);
  checkPairs(sources, entries);
  const packages = [];
  let bytes = 0;
  for (const entry of entries) {
    const pkg = await fetchPackage(sources.get(entry.source), entry, testOrigin, nodeKeys);
    bytes += pkg.files.reduce((n, f) => n + f.data.length, 0);
    const same = packages.find((p) => p.tool === pkg.tool && p.version === pkg.version);
    if (same) {
      // Dos zips de Node con el mismo npm: valen si los ficheros son idénticos; si no, se para.
      const key = (p) =>
        JSON.stringify(
          p.files.map((f) => [f.path, sha256Hex(f.data)]).sort(([a], [b]) => compareBytes(a, b)),
        );
      if (key(same) !== key(pkg))
        fail(`${pkg.tool} ${pkg.version}: dos orígenes con ficheros distintos`);
      console.error(`ok ${pkg.source} ${entry.version} (igual que ${same.source}, se omite)`);
      continue;
    }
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
    nodeKeys: opts.nodeKeys,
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

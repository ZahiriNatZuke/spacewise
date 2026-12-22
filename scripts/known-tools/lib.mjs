// Utilidades compartidas de `update.mjs` y `propose.mjs` (REQ-074, REQ-075).
// Solo módulos incorporados de Node. Todo lo descargado se procesa en memoria: nunca se escribe a
// disco ni se ejecuta; solo se leen sus bytes (tar/zip) y se calculan hashes.

import { createHash } from 'node:crypto';
import { crc32, gunzipSync, inflateRawSync } from 'node:zlib';

export const USER_AGENT = 'spacewise-known-tools';
export const MAX_DOWNLOAD_BYTES = 100 * 1024 * 1024;
export const TIMEOUT_MS = 120_000;
export const MAX_REDIRECTS = 5;

/** Total de bytes descargados en este proceso (informativo). */
export const stats = { downloadedBytes: 0 };

// Orígenes permitidos (HTTPS). Los releases de GitHub redirigen a su CDN de objetos.
export const ALLOWED_HOSTS = new Set([
  'registry.npmjs.org',
  'pypi.org',
  'files.pythonhosted.org',
  'github.com',
  'nodejs.org',
  'api.github.com',
  'objects.githubusercontent.com',
  'release-assets.githubusercontent.com',
]);

export function fail(message) {
  throw new Error(message);
}

export function sha256Hex(buf) {
  return createHash('sha256').update(buf).digest('hex');
}

export function sha512Integrity(buf) {
  return `sha512-${createHash('sha512').update(buf).digest('base64')}`;
}

/** Comprueba `buf` contra una integridad `sha512-<base64>` o `sha256:<hex>`. */
export function verifyIntegrity(buf, expected, what) {
  let actual;
  if (/^sha512-[A-Za-z0-9+/]+={0,2}$/.test(expected)) actual = sha512Integrity(buf);
  else if (/^sha256:[0-9a-f]{64}$/.test(expected)) actual = `sha256:${sha256Hex(buf)}`;
  else fail(`${what}: formato de integridad no soportado: ${expected}`);
  if (actual !== expected) {
    fail(`${what}: la integridad no cuadra (esperada ${expected}, calculada ${actual})`);
  }
}

/**
 * Valida una URL antes de pedirla: HTTPS y host de la lista. `testOrigin` (solo para pruebas con un
 * registro simulado local) admite además ese origen exacto, p. ej. http://127.0.0.1:1234.
 */
export function checkUrl(raw, testOrigin) {
  let u;
  try {
    u = new URL(raw);
  } catch {
    fail(`URL no válida: ${raw}`);
  }
  if (testOrigin && u.origin === testOrigin) return u;
  if (u.protocol !== 'https:') fail(`solo HTTPS: ${raw}`);
  if (u.username || u.password) fail(`la URL no puede llevar credenciales: ${raw}`);
  if (!ALLOWED_HOSTS.has(u.hostname)) fail(`origen no permitido: ${u.hostname}`);
  return u;
}

/** Descarga a memoria con tope de tamaño y de tiempo; sigue redirecciones validando cada salto. */
export async function download(
  url,
  { testOrigin, headers = {}, maxBytes = MAX_DOWNLOAD_BYTES } = {},
) {
  let current = checkUrl(url, testOrigin);
  for (let hop = 0; hop <= MAX_REDIRECTS; hop++) {
    const res = await fetch(current, {
      redirect: 'manual',
      headers: { 'user-agent': USER_AGENT, ...headers },
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
    if (res.status >= 300 && res.status < 400) {
      const loc = res.headers.get('location');
      if (!loc) fail(`redirección sin destino desde ${current.href}`);
      current = checkUrl(new URL(loc, current).href, testOrigin);
      await res.body?.cancel();
      continue;
    }
    if (!res.ok) fail(`HTTP ${res.status} al descargar ${current.href}`);
    const declared = Number(res.headers.get('content-length') ?? 0);
    if (declared > maxBytes) fail(`${current.href}: ${declared} bytes superan el tope ${maxBytes}`);
    const chunks = [];
    let total = 0;
    for await (const chunk of res.body) {
      total += chunk.length;
      if (total > maxBytes) fail(`${current.href}: supera el tope de ${maxBytes} bytes`);
      chunks.push(chunk);
    }
    stats.downloadedBytes += total;
    return Buffer.concat(chunks);
  }
  return fail(`demasiadas redirecciones al descargar ${url}`);
}

export async function downloadJson(url, opts) {
  return JSON.parse((await download(url, opts)).toString('utf8'));
}

function safeRelPath(p, where) {
  if (
    p === '' ||
    p.startsWith('/') ||
    p.includes('\\') ||
    p.includes('\0') ||
    /^[A-Za-z]:/.test(p) ||
    p.split('/').some((s) => s === '..' || s === '' || s === '.')
  ) {
    fail(`${where}: ruta no segura en el paquete: ${JSON.stringify(p)}`);
  }
  return p;
}

function tarString(buf, start, len) {
  const slice = buf.subarray(start, start + len);
  const nul = slice.indexOf(0);
  return slice.subarray(0, nul === -1 ? len : nul).toString('utf8');
}

function parsePax(data) {
  const out = {};
  let i = 0;
  while (i < data.length) {
    const sp = data.indexOf(0x20, i);
    if (sp === -1) break;
    const len = Number(data.subarray(i, sp).toString('ascii'));
    if (!Number.isInteger(len) || len <= 0) fail('registro pax no válido');
    const rec = data.subarray(sp + 1, i + len - 1).toString('utf8');
    const eq = rec.indexOf('=');
    if (eq > 0) out[rec.slice(0, eq)] = rec.slice(eq + 1);
    i += len;
  }
  return out;
}

/** Lista `{path, data}` de un `.tgz` (sin la carpeta raíz `package/`). Falla con enlaces. */
export function readTgz(buf, what) {
  const tar = gunzipSync(buf, { maxOutputLength: 4 * MAX_DOWNLOAD_BYTES });
  const files = [];
  let off = 0;
  let paxPath = null;
  let longName = null;
  while (off + 512 <= tar.length) {
    const header = tar.subarray(off, off + 512);
    if (header.every((b) => b === 0)) break;
    const type = String.fromCharCode(header[156] || 0x30);
    const sizeStr = tarString(header, 124, 12).trim();
    const size = sizeStr === '' ? 0 : parseInt(sizeStr, 8);
    if (!Number.isInteger(size) || size < 0) fail(`${what}: tamaño de entrada tar no válido`);
    const dataStart = off + 512;
    const data = tar.subarray(dataStart, dataStart + size);
    if (data.length !== size) fail(`${what}: tar truncado`);
    off = dataStart + Math.ceil(size / 512) * 512;
    if (type === 'x') {
      paxPath = parsePax(data).path ?? paxPath;
      continue;
    }
    if (type === 'g') continue;
    if (type === 'L') {
      longName = tarString(data, 0, data.length);
      continue;
    }
    let name = tarString(header, 0, 100);
    const prefix = tarString(header, 345, 155);
    if (prefix) name = `${prefix}/${name}`;
    if (longName !== null) name = longName;
    if (paxPath !== null) name = paxPath;
    paxPath = null;
    longName = null;
    if (type === '5') continue;
    if (type !== '0' && type !== '7')
      fail(`${what}: tipo de entrada tar no admitido (${type}): ${name}`);
    const slash = name.indexOf('/');
    if (slash === -1) fail(`${what}: entrada fuera de la carpeta raíz: ${name}`);
    files.push({ path: safeRelPath(name.slice(slash + 1), what), data });
  }
  if (files.length === 0) fail(`${what}: tarball vacío`);
  return files;
}

/** Lista `{path, data}` de un `.zip` o `.whl` (en memoria; CRC y tamaño verificados). */
export function readZip(buf, what) {
  let eocd = -1;
  for (let i = buf.length - 22; i >= Math.max(0, buf.length - 22 - 65535); i--) {
    if (buf.readUInt32LE(i) === 0x06054b50) {
      eocd = i;
      break;
    }
  }
  if (eocd === -1) fail(`${what}: no es un zip válido`);
  const total = buf.readUInt16LE(eocd + 10);
  let cd = buf.readUInt32LE(eocd + 16);
  if (total === 0xffff || cd === 0xffffffff) fail(`${what}: zip64 no admitido`);
  const files = [];
  const seen = new Set();
  for (let n = 0; n < total; n++) {
    if (buf.readUInt32LE(cd) !== 0x02014b50) fail(`${what}: directorio central dañado`);
    const flags = buf.readUInt16LE(cd + 8);
    const method = buf.readUInt16LE(cd + 10);
    const crc = buf.readUInt32LE(cd + 16);
    const csize = buf.readUInt32LE(cd + 20);
    const usize = buf.readUInt32LE(cd + 24);
    const nlen = buf.readUInt16LE(cd + 28);
    const elen = buf.readUInt16LE(cd + 30);
    const clen = buf.readUInt16LE(cd + 32);
    const lho = buf.readUInt32LE(cd + 42);
    const name = buf.subarray(cd + 46, cd + 46 + nlen).toString(flags & 0x800 ? 'utf8' : 'latin1');
    cd += 46 + nlen + elen + clen;
    if (name.endsWith('/')) continue;
    if (flags & 1) fail(`${what}: entrada cifrada: ${name}`);
    if (buf.readUInt32LE(lho) !== 0x04034b50) fail(`${what}: cabecera local dañada: ${name}`);
    const start = lho + 30 + buf.readUInt16LE(lho + 26) + buf.readUInt16LE(lho + 28);
    const raw = buf.subarray(start, start + csize);
    let data;
    if (method === 0) data = raw;
    else if (method === 8) data = inflateRawSync(raw, { maxOutputLength: usize + 1 });
    else fail(`${what}: método de compresión ${method} no admitido: ${name}`);
    if (data.length !== usize) fail(`${what}: tamaño no cuadra: ${name}`);
    if (crc32(data) !== crc) fail(`${what}: CRC no cuadra: ${name}`);
    const path = safeRelPath(name, what);
    if (seen.has(path)) fail(`${what}: entrada duplicada: ${path}`);
    seen.add(path);
    files.push({ path, data });
  }
  if (files.length === 0) fail(`${what}: zip vacío`);
  return files;
}

/** Línea `<sha256>  <nombre>` de un `SHASUMS256.txt` de Node: exactamente una por fichero. */
export function shasumOf(text, fileName, what) {
  const hits = text
    .split(String.fromCharCode(10))
    .map((l) => /^([0-9a-f]{64}) [ *](.+)$/.exec(l.trim()))
    .filter((m) => m && m[2] === fileName);
  if (hits.length !== 1) fail(`${what}: SHASUMS256.txt no tiene una línea única para ${fileName}`);
  return hits[0][1];
}

export function compareVersions(a, b) {
  const pa = a.split('.').map(Number);
  const pb = b.split('.').map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d !== 0) return d;
  }
  return 0;
}

export function compareBytes(a, b) {
  return a < b ? -1 : a > b ? 1 : 0;
}

/**
 * Npm versions that a pinned Node zip carries and the list does not pin from the registry. The
 * verifier compares an npm with both variants of its version: with only the one of Node in the
 * table, the official npm of the registry shows as untrusted.
 */
export function unpairedNpm(sources, entries) {
  const of = (tool) => new Set(sources.filter((s) => s.tool === tool).map((s) => s.id));
  const [registry, node] = [of('npm'), of('npm-node')];
  if (registry.size === 0) return [];
  const pinned = new Set(entries.filter((e) => registry.has(e.source)).map((e) => e.version));
  const carried = new Set(entries.filter((e) => node.has(e.source)).map((e) => e.npm));
  return [...carried].filter((v) => !pinned.has(v));
}

/** True for a real calendar day written as `YYYY-MM-DD`. */
export function isDay(value) {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const t = Date.parse(`${value}T00:00:00Z`);
  return Number.isFinite(t) && new Date(t).toISOString().slice(0, 10) === value;
}

/**
 * Canonical form of the table: one line per hash, path and version, sorted keys, `\n` at the end.
 * Same content, same bytes.
 */
export function serializeTable(table) {
  const lines = ['{', `  "schema": ${table.schema},`, '  "hashes": ['];
  table.hashes.forEach((h, i) => lines.push(`    "${h}"${i < table.hashes.length - 1 ? ',' : ''}`));
  lines.push('  ],', '  "paths": [');
  table.paths.forEach((p, i) =>
    lines.push(`    ${JSON.stringify(p)}${i < table.paths.length - 1 ? ',' : ''}`),
  );
  lines.push('  ],', `  "files": ${JSON.stringify(table.files)},`, '  "tools": {');
  const tools = Object.keys(table.tools).sort(compareBytes);
  tools.forEach((tool, ti) => {
    lines.push(`    ${JSON.stringify(tool)}: {`);
    const versions = Object.keys(table.tools[tool]).sort(compareVersions);
    versions.forEach((v, vi) => {
      const e = table.tools[tool][v];
      const body = `{"source":${JSON.stringify(e.source)},"integrity":${JSON.stringify(e.integrity)},"files":${JSON.stringify(e.files)}}`;
      lines.push(`      ${JSON.stringify(v)}: ${body}${vi < versions.length - 1 ? ',' : ''}`);
    });
    lines.push(`    }${ti < tools.length - 1 ? ',' : ''}`);
  });
  lines.push('  }', '}');
  return `${lines.join('\n')}\n`;
}

/**
 * Builds the table (schema 2) from `{tool, version, source, integrity, files}`. `hashes` and `paths`
 * hold each value once, `files` each distinct `[path, hash]` pair, and a version lists indexes of
 * `files`: most files of a version are the same as in the one before.
 */
export function buildTable(packages) {
  const hashSet = new Set();
  const perPackage = packages.map((p) => {
    const files = p.files
      .map((f) => ({ path: f.path, hash: sha256Hex(f.data) }))
      .sort((x, y) => compareBytes(x.path, y.path));
    for (const f of files) hashSet.add(f.hash);
    return { ...p, files };
  });
  const hashes = [...hashSet].sort(compareBytes);
  const hashIndex = new Map(hashes.map((h, i) => [h, i]));
  const paths = [...new Set(perPackage.flatMap((p) => p.files.map((f) => f.path)))].sort(
    compareBytes,
  );
  const pathIndex = new Map(paths.map((p, i) => [p, i]));
  const pairKey = (f) => `${pathIndex.get(f.path)},${hashIndex.get(f.hash)}`;
  const files = [...new Set(perPackage.flatMap((p) => p.files.map(pairKey)))]
    .map((k) => k.split(',').map(Number))
    .sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const fileIndex = new Map(files.map((f, i) => [f.join(','), i]));
  const tools = {};
  for (const p of perPackage) {
    tools[p.tool] ??= {};
    if (tools[p.tool][p.version]) fail(`versión repetida: ${p.tool} ${p.version}`);
    tools[p.tool][p.version] = {
      source: p.source,
      integrity: p.integrity,
      files: p.files.map((f) => fileIndex.get(pairKey(f))),
    };
  }
  return { schema: 2, hashes, paths, files, tools };
}

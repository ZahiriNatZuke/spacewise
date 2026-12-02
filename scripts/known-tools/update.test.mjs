// Pruebas de update.mjs y propose.mjs contra un registro simulado local (REQ-075, T41).
// Ejecutar: node --test scripts/known-tools/
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { crc32, gzipSync } from 'node:zlib';
import { propose } from './propose.mjs';

const UPDATE = join(import.meta.dirname, 'update.mjs');

function tarHeader(name, size) {
  const h = Buffer.alloc(512);
  h.write(name, 0, 100);
  h.write('0000644\0', 100);
  h.write('0000000\0', 108);
  h.write('0000000\0', 116);
  h.write(`${size.toString(8).padStart(11, '0')}\0`, 124);
  h.write('00000000000\0', 136);
  h.write('        ', 148);
  h.write('0', 156);
  h.write('ustar\0', 257);
  h.write('00', 263);
  let sum = 0;
  for (const b of h) sum += b;
  h.write(`${sum.toString(8).padStart(6, '0')}\0 `, 148);
  return h;
}

function makeTgz(files) {
  const parts = [];
  for (const [name, content] of Object.entries(files)) {
    const data = Buffer.from(content);
    parts.push(tarHeader(`package/${name}`, data.length), data);
    parts.push(Buffer.alloc((512 - (data.length % 512)) % 512));
  }
  parts.push(Buffer.alloc(1024));
  return gzipSync(Buffer.concat(parts));
}

const sri = (buf) => `sha512-${createHash('sha512').update(buf).digest('base64')}`;

let server;
let origin;
let dir;
const routes = new Map();

before(async () => {
  dir = mkdtempSync(join(tmpdir(), 'known-tools-test-'));
  server = createServer((req, res) => {
    const body = routes.get(req.url);
    if (!body) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200).end(body);
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  origin = `http://127.0.0.1:${server.address().port}`;
});

after(() => {
  server.close();
  rmSync(dir, { recursive: true, force: true });
});

function writeVersions(entries) {
  const path = join(dir, 'versions.json');
  writeFileSync(
    path,
    JSON.stringify({
      schema: 1,
      minAgeDays: 7,
      sources: [{ id: 'npm', tool: 'npm', kind: 'npm', package: 'npm', branches: ['1'], max: 5 }],
      entries,
    }),
  );
  return path;
}

// Asíncrono: el servidor simulado vive en este proceso y un execFileSync lo bloquearía.
function run(args) {
  return new Promise((resolve) => {
    execFile(
      process.execPath,
      [UPDATE, ...args, '--test-origin', origin],
      { encoding: 'utf8', timeout: 30_000 },
      (err, stdout, stderr) => resolve({ code: err ? (err.code ?? 1) : 0, stdout, stderr }),
    );
  });
}

test('dos versiones que comparten ficheros: cada hash una vez y salida determinista', async () => {
  const a = makeTgz({ 'a.js': 'igual', 'b.js': 'solo-1' });
  const b = makeTgz({ 'a.js': 'igual', 'b.js': 'solo-2' });
  routes.set('/npm-1.0.0.tgz', a);
  routes.set('/npm-1.0.1.tgz', b);
  const versions = writeVersions([
    { source: 'npm', version: '1.0.1', url: `${origin}/npm-1.0.1.tgz`, integrity: sri(b) },
    { source: 'npm', version: '1.0.0', url: `${origin}/npm-1.0.0.tgz`, integrity: sri(a) },
  ]);
  const out1 = join(dir, 'o1.json');
  const out2 = join(dir, 'o2.json');
  assert.equal((await run(['--versions', versions, '--out', out1])).code, 0);
  assert.equal((await run(['--versions', versions, '--out', out2])).code, 0);
  const t1 = readFileSync(out1, 'utf8');
  assert.equal(t1, readFileSync(out2, 'utf8'));
  const table = JSON.parse(t1);
  assert.equal(table.hashes.length, 3);
  assert.deepEqual(
    table.tools.npm['1.0.0'].files.map((f) => f[0]),
    ['a.js', 'b.js'],
  );
  assert.equal(table.tools.npm['1.0.0'].files[0][1], table.tools.npm['1.0.1'].files[0][1]);
  assert.equal((await run(['--check', '--versions', versions, '--out', out1])).code, 0);
});

test('--check con una tabla versionada distinta falla', async () => {
  const a = makeTgz({ 'a.js': 'x' });
  routes.set('/c.tgz', a);
  const versions = writeVersions([
    { source: 'npm', version: '1.0.0', url: `${origin}/c.tgz`, integrity: sri(a) },
  ]);
  const out = join(dir, 'check.json');
  assert.equal((await run(['--versions', versions, '--out', out])).code, 0);
  writeFileSync(out, `${readFileSync(out, 'utf8')} `);
  const r = await run(['--check', '--versions', versions, '--out', out]);
  assert.equal(r.code, 1);
  assert.match(r.stderr, /no es idéntica/);
});

test('sha512 que no cuadra: falla sin escribir la tabla', async () => {
  const a = makeTgz({ 'a.js': 'x' });
  routes.set('/bad.tgz', a);
  const versions = writeVersions([
    {
      source: 'npm',
      version: '1.0.0',
      url: `${origin}/bad.tgz`,
      integrity: sri(Buffer.from('otro')),
    },
  ]);
  const out = join(dir, 'bad.json');
  const r = await run(['--versions', versions, '--out', out]);
  assert.equal(r.code, 1);
  assert.match(r.stderr, /la integridad no cuadra/);
  assert.throws(() => readFileSync(out));
});

test('URL fuera de los orígenes permitidos: falla', async () => {
  const versions = writeVersions([
    {
      source: 'npm',
      version: '1.0.0',
      url: 'https://example.com/npm-1.0.0.tgz',
      integrity: sri(Buffer.from('x')),
    },
  ]);
  const r = await run(['--versions', versions, '--out', join(dir, 'x.json')]);
  assert.equal(r.code, 1);
  assert.match(r.stderr, /origen oficial/);
});

test('propose: 3 días no entra y 8 días sí', async () => {
  const now = new Date('2026-12-10T00:00:00Z');
  const tgz = (v) => ({
    dist: { tarball: `${origin}/npm-${v}.tgz`, integrity: sri(Buffer.from(v)) },
  });
  routes.set(
    '/npm',
    JSON.stringify({
      versions: { '1.0.0': tgz('1.0.0'), '1.0.1': tgz('1.0.1') },
      time: { '1.0.0': '2026-12-02T00:00:00Z', '1.0.1': '2026-12-07T00:00:00Z' },
    }),
  );
  const versions = writeVersions([]);
  const { added } = await propose({ versionsPath: versions, now, testOrigin: origin });
  assert.deepEqual(
    added.map((a) => a.version),
    ['1.0.0'],
  );
});

function makeZip(files) {
  const locals = [];
  const central = [];
  let offset = 0;
  for (const [name, content] of Object.entries(files)) {
    const data = Buffer.from(content);
    const nameBuf = Buffer.from(name);
    const crc = crc32(data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(data.length, 22);
    local.writeUInt16LE(nameBuf.length, 26);
    const cen = Buffer.alloc(46);
    cen.writeUInt32LE(0x02014b50, 0);
    cen.writeUInt16LE(20, 4);
    cen.writeUInt16LE(20, 6);
    cen.writeUInt32LE(crc, 16);
    cen.writeUInt32LE(data.length, 20);
    cen.writeUInt32LE(data.length, 24);
    cen.writeUInt16LE(nameBuf.length, 28);
    cen.writeUInt32LE(offset, 42);
    locals.push(local, nameBuf, data);
    central.push(cen, nameBuf);
    offset += 30 + nameBuf.length + data.length;
  }
  const cd = Buffer.concat(central);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(Object.keys(files).length, 8);
  eocd.writeUInt16LE(Object.keys(files).length, 10);
  eocd.writeUInt32LE(cd.length, 12);
  eocd.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, cd, eocd]);
}

const sha256 = (buf) => `sha256:${createHash('sha256').update(buf).digest('hex')}`;

function nodeVersions(version, integrity) {
  const path = join(dir, 'versions-node.json');
  writeFileSync(
    path,
    JSON.stringify({
      schema: 1,
      minAgeDays: 7,
      sources: [{ id: 'node-npm', tool: 'npm-node', kind: 'node-zip', branches: ['9'], max: 1 }],
      entries: [
        {
          source: 'node-npm',
          version,
          url: `${origin}/dist/v${version}/node-v${version}-win-x64.zip`,
          integrity,
        },
      ],
    }),
  );
  return path;
}

function serveNodeZip(version, files, sumsIntegrity) {
  const zip = makeZip(files);
  const name = `node-v${version}-win-x64.zip`;
  routes.set(`/dist/v${version}/${name}`, zip);
  routes.set(
    `/dist/v${version}/SHASUMS256.txt`,
    `${(sumsIntegrity ?? sha256(zip)).replace('sha256:', '')}  ${name}\n`,
  );
  return zip;
}

test('zip de Node: solo node_modules/npm entra, como npm-node y con la versión de su package.json', async () => {
  const root = 'node-v9.1.0-win-x64';
  const zip = serveNodeZip('9.1.0', {
    [`${root}/node.exe`]: 'no entra',
    [`${root}/node_modules/npm/package.json`]: '{"version":"9.9.9"}',
    [`${root}/node_modules/npm/lib/a.js`]: 'a',
    [`${root}/node_modules/corepack/package.json`]: '{}',
  });
  const out = join(dir, 'node.json');
  const versions = nodeVersions('9.1.0', sha256(zip));
  assert.equal((await run(['--versions', versions, '--out', out])).code, 0);
  const table = JSON.parse(readFileSync(out, 'utf8'));
  assert.deepEqual(Object.keys(table.tools), ['npm-node']);
  assert.deepEqual(
    table.tools['npm-node']['9.9.9'].files.map((f) => f[0]),
    ['lib/a.js', 'package.json'],
  );
});

test('zip de Node: integridad fijada o SHASUMS256.txt que no cuadran: falla sin escribir', async () => {
  const root = 'node-v9.2.0-win-x64';
  const zip = serveNodeZip('9.2.0', {
    [`${root}/node_modules/npm/package.json`]: '{"version":"9.9.9"}',
  });
  const wrongPinned = join(dir, 'node-bad1.json');
  let r = await run([
    '--versions',
    nodeVersions('9.2.0', sha256(Buffer.from('otro'))),
    '--out',
    wrongPinned,
  ]);
  assert.equal(r.code, 1);
  assert.match(r.stderr, /la integridad no cuadra/);
  assert.throws(() => readFileSync(wrongPinned));
  // El zip cuadra con la integridad fijada pero el SHASUMS256.txt publicado dice otra cosa.
  serveNodeZip(
    '9.2.0',
    { [`${root}/node_modules/npm/package.json`]: '{"version":"9.9.9"}' },
    sha256(Buffer.from('x')),
  );
  routes.set(`/dist/v9.2.0/node-v9.2.0-win-x64.zip`, zip);
  const wrongSums = join(dir, 'node-bad2.json');
  r = await run(['--versions', nodeVersions('9.2.0', sha256(zip)), '--out', wrongSums]);
  assert.equal(r.code, 1);
  assert.match(r.stderr, /SHASUMS256.txt no cuadra/);
  assert.throws(() => readFileSync(wrongSums));
});

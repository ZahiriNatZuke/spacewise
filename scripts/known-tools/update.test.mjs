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
import { gzipSync } from 'node:zlib';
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

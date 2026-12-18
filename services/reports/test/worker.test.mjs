import test from 'node:test';
import assert from 'node:assert/strict';
import { originKey } from '../src/origin.mjs';
import worker from '../src/worker.mjs';
import { base, makeEnv, post, report, setup, contract } from './helpers.mjs';

const ip = { 'cf-connecting-ip': '203.0.113.9' };

test('accepts a contract example end to end', async () => {
  const { ledger, gh } = setup();
  for (const { report: r } of contract.valid) {
    const res = await worker.fetch(post(r, ip), makeEnv(ledger));
    assert.equal(res.status, 202);
    assert.deepEqual(await res.json(), { status: 'accepted' });
  }
  assert.ok(gh.issues.length >= 1);
});

test('rejects a report with an extra field with 400', async () => {
  const { ledger, gh } = setup();
  const res = await worker.fetch(post({ ...base, extra: 1 }, ip), makeEnv(ledger));
  assert.equal(res.status, 400);
  assert.deepEqual(await res.json(), { status: 'rejected' });
  assert.equal(gh.calls.length, 0);
});

test('huge body without content-length is cut at 2048 real bytes with 413', async () => {
  const { ledger } = setup();
  const big = new Request('https://x.test/v1/reports', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: new ReadableStream({
      start(c) {
        c.enqueue(new TextEncoder().encode('x'.repeat(5000)));
        c.close();
      },
    }),
    duplex: 'half',
  });
  assert.equal(big.headers.get('content-length'), null);
  const res = await worker.fetch(big, makeEnv(ledger));
  assert.equal(res.status, 413);
});

test('declared content-length over the limit gives 413', async () => {
  const { ledger } = setup();
  const res = await worker.fetch(post('x', { ...ip, 'content-length': '999999' }), makeEnv(ledger));
  assert.equal(res.status, 413);
});

test('wrong content type 415, malformed JSON 400, other route 404, other method 405', async () => {
  const { ledger } = setup();
  const env = makeEnv(ledger);
  assert.equal((await worker.fetch(post('{}', { 'content-type': 'text/plain' }), env)).status, 415);
  assert.equal((await worker.fetch(post('{nope', ip), env)).status, 400);
  assert.equal(
    (await worker.fetch(new Request('https://x.test/other', { method: 'POST' }), env)).status,
    404,
  );
  assert.equal((await worker.fetch(new Request('https://x.test/v1/reports'), env)).status, 405);
});

test('kill switch: 410, does not read the body nor call anyone', async () => {
  const { ledger, gh } = setup();
  const env = makeEnv(ledger, { ENABLED: 'false' });
  let read = false;
  const req = post(report(), ip);
  Object.defineProperty(req, 'body', {
    get() {
      read = true;
      return null;
    },
  });
  const res = await worker.fetch(req, env);
  assert.equal(res.status, 410);
  assert.deepEqual(await res.json(), { status: 'disabled' });
  assert.equal(read, false);
  assert.equal(gh.calls.length, 0);
  assert.equal(env.ORIGIN_LIMIT.keys.length, 0);
});

test('origin limit: 429 when the limiter refuses; key is the address, fixed key when missing', async () => {
  const { ledger, gh } = setup();
  const env = makeEnv(ledger);
  env.ORIGIN_LIMIT.allow = false;
  const res = await worker.fetch(post(report(), ip), env);
  assert.equal(res.status, 429);
  assert.deepEqual(await res.json(), { status: 'limited' });
  assert.equal(gh.calls.length, 0);
  await worker.fetch(post(report()), env);
  assert.deepEqual(env.ORIGIN_LIMIT.keys, ['203.0.113.9', 'no-origin']);
});

test('the address does not reach the ledger request, storage or GitHub', async () => {
  const { ledger, gh, storage } = setup();
  const env = makeEnv(ledger);
  let seen = '';
  env.REPORT_LEDGER.get = () => ({
    fetch: async (req) => {
      seen = JSON.stringify([...req.headers]) + req.url + (await req.clone().text());
      return ledger.fetch(req);
    },
  });
  await worker.fetch(post(report(), ip), env);
  const dump =
    seen +
    JSON.stringify([...storage.map]) +
    JSON.stringify(gh.calls.map((c) => [c.url, c.init.body]));
  assert.ok(!dump.includes('203.0.113.9'));
});

test('GitHub failure gives 503 unavailable without detail', async () => {
  const { ledger, gh } = setup();
  gh.failAll = true;
  const res = await worker.fetch(post(report(), ip), makeEnv(ledger));
  assert.equal(res.status, 503);
  assert.deepEqual(await res.json(), { status: 'unavailable' });
});

test('an IPv6 origin is its /64', () => {
  assert.equal(originKey('203.0.113.9'), '203.0.113.9');
  assert.equal(originKey('2001:db8:1:2:3:4:5:6'), '2001:db8:1:2::/64');
  assert.equal(originKey('2001:0DB8:1:2::9'), '2001:db8:1:2::/64');
  assert.equal(originKey('2001:db8::1'), '2001:db8:0:0::/64');
  assert.equal(originKey('::1'), '0:0:0:0::/64');
});

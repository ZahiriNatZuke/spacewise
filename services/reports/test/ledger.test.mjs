import test from 'node:test';
import assert from 'node:assert/strict';
import { bodyFor } from '../src/issue.mjs';
import { report, setup, submit } from './helpers.mjs';
import { signatureOf } from '../src/signature.mjs';

const id = (n) => n.toString(16).padStart(32, '0');

const oob = (len, index) => `index out of bounds: the len is ${len} but the index is ${index}`;

test('first report creates one issue with labels and a hidden marker', async () => {
  const { ledger, gh } = setup();
  const r = await submit(ledger, report({ id: id(1) }));
  assert.deepEqual([r.code, r.status], [202, 'accepted']);
  assert.equal(gh.issues.length, 1);
  assert.deepEqual(gh.issues[0].labels, ['crash-report', 'bug']);
  assert.match(gh.issues[0].body, /^<!-- spacewise-report:[0-9a-f]{64} -->/);
  // The title carries no text of the report: only the kind and 8 digits of the signature.
  const signature = await signatureOf(report({ id: id(1) }));
  assert.equal(gh.issues[0].title, `[panic] crash report ${signature.slice(0, 8)}`);
  assert.ok(!gh.issues[0].title.includes('scan.rs'));
  assert.ok(gh.issues[0].body.includes('place: src-tauri/src/ipc/scan.rs:120'));
  assert.ok(!gh.issues[0].title.includes('index out of bounds'));
});

test('GitHub calls carry the required headers, timeout signal and manual redirect', async () => {
  const { ledger, gh } = setup();
  await submit(ledger, report({ id: id(1) }));
  const { init } = gh.calls[0];
  assert.equal(init.redirect, 'manual');
  assert.ok(init.signal instanceof AbortSignal);
  assert.equal(init.headers.Accept, 'application/vnd.github+json');
  assert.equal(init.headers['X-GitHub-Api-Version'], '2022-11-28');
  assert.equal(init.headers['User-Agent'], 'spacewise-reports');
  assert.equal(init.headers.Authorization, 'Bearer test-token');
});

test('same id twice counts once and answers 202', async () => {
  const { ledger, gh } = setup();
  await submit(ledger, report({ id: id(1) }));
  const second = await submit(ledger, report({ id: id(1) }));
  assert.equal(second.code, 202);
  assert.equal(gh.issues.length, 1);
  assert.match(gh.issues[0].body, /Occurrences: 1\n/);
  assert.equal(gh.calls.length, 1);
});

test('a repeat with a new id and version updates counter and versions, numbers normalised', async () => {
  const { ledger, gh } = setup();
  await submit(ledger, report({ id: id(1), message: oob(3, 7) }));
  await submit(ledger, report({ id: id(2), version: '0.5.1', message: oob(10, 42) }));
  assert.equal(gh.issues.length, 1);
  assert.match(gh.issues[0].body, /Occurrences: 2\n/);
  assert.match(gh.issues[0].body, /Versions seen: 0\.5\.0, 0\.5\.1\n/);
});

test('a closed issue is updated but never reopened', async () => {
  const { ledger, gh } = setup();
  await submit(ledger, report({ id: id(1) }));
  gh.issues[0].state = 'closed';
  await submit(ledger, report({ id: id(2) }));
  assert.equal(gh.issues[0].state, 'closed');
  assert.ok(!gh.calls.some((c) => c.init.body?.includes('"state"')));
});

test('a vanished issue (404) is replaced by a new one', async () => {
  const { ledger, gh } = setup();
  await submit(ledger, report({ id: id(1) }));
  gh.issues[0].deleted = true;
  const r = await submit(ledger, report({ id: id(2) }));
  assert.equal(r.code, 202);
  assert.equal(gh.issues.filter((i) => !i.deleted).length, 1);
});

test('two simultaneous equal reports create one issue with counter 2', async () => {
  const { ledger, gh } = setup();
  const [a, b] = await Promise.all([
    submit(ledger, report({ id: id(1) })),
    submit(ledger, report({ id: id(2) })),
  ]);
  assert.deepEqual([a.code, b.code], [202, 202]);
  assert.equal(gh.issues.length, 1);
  assert.match(gh.issues[0].body, /Occurrences: 2\n/);
});

test('lost answer after creating: the retry finds the marker and does not duplicate', async () => {
  const { ledger, gh } = setup();
  gh.losePost = 1;
  const first = await submit(ledger, report({ id: id(1) }));
  assert.deepEqual([first.code, first.status], [503, 'unavailable']);
  assert.equal(gh.issues.length, 1);
  const retry = await submit(ledger, report({ id: id(1) }));
  assert.equal(retry.code, 202);
  assert.equal(gh.issues.length, 1);
  assert.match(gh.issues[0].body, /Occurrences: 1\n/);
});

test('GitHub 5xx answers 503, the attempt counts and the id is not marked seen; retry works', async () => {
  const { ledger, gh, storage } = setup();
  gh.failPost = 1;
  const first = await submit(ledger, report({ id: id(1) }));
  assert.equal(first.code, 503);
  assert.equal(storage.map.has(`seen:${id(1)}`), false);
  assert.equal(storage.map.get('day:2026-12-17').created, 1);
  const retry = await submit(ledger, report({ id: id(1) }));
  assert.equal(retry.code, 202);
  assert.equal(gh.issues.length, 1);
});

test('GitHub down for reads too: still 503, no exception leaks', async () => {
  const { ledger, gh } = setup();
  gh.failAll = true;
  const r = await submit(ledger, report({ id: id(1) }));
  assert.deepEqual([r.code, r.status], [503, 'unavailable']);
});

test('daily issue quota: exhausted answers 429, next UTC day resets it; repeats still count', async () => {
  const { ledger, gh, clock } = setup({ DAILY_LIMIT: '2' });
  for (let i = 1; i <= 2; i += 1) {
    await submit(ledger, report({ id: id(i), place: `dep:crate${i}`, kind: 'startup' }));
  }
  const over = await submit(ledger, report({ id: id(3), place: 'dep:crate3', kind: 'startup' }));
  assert.deepEqual([over.code, over.status], [429, 'limited']);
  const repeat = await submit(ledger, report({ id: id(4), place: 'dep:crate1', kind: 'startup' }));
  assert.equal(repeat.code, 202);
  clock.t += 86_400_000;
  const next = await submit(ledger, report({ id: id(3), place: 'dep:crate3', kind: 'startup' }));
  assert.equal(next.code, 202);
  assert.equal(gh.issues.length, 3);
});

test('accepted-per-day cap of 500 answers 429', async () => {
  const { ledger, storage } = setup();
  await storage.put('day:2026-12-17', { accepted: 500, created: 0 });
  const r = await submit(ledger, report({ id: id(1) }));
  assert.equal(r.code, 429);
});

test('alarm drops old ids and past days but keeps signatures', async () => {
  const { ledger, storage, clock } = setup();
  await submit(ledger, report({ id: id(1) }));
  assert.ok(storage.alarm > clock.t);
  clock.t += 91 * 86_400_000;
  await ledger.alarm();
  const keys = [...storage.map.keys()];
  assert.ok(!keys.some((k) => k.startsWith('seen:') || k.startsWith('day:')));
  assert.ok(keys.some((k) => k.startsWith('sig:')));
});

test('content with backticks and hashes cannot close the code block or format', () => {
  // Free text no longer reaches an issue; this is the second barrier.
  const body = bodyFor(report({ message: '`````` # H ## ``` - [x](y) *b*' }), 'sig', 1, ['0.5.0']);
  const lines = body.split('\n');
  const open = lines.findIndex((l) => l.startsWith('`') && l.endsWith('text'));
  const fence = lines[open].slice(0, -4);
  const close = lines.indexOf(fence, open + 1);
  assert.ok(fence.length >= 7);
  assert.ok(close > open);
  // Everything between the fences is the data block; nothing else holds received text.
  const outside = [...lines.slice(0, open), ...lines.slice(close + 1)].join('\n');
  assert.ok(!outside.includes('# H'));
  assert.ok(!body.includes('@'));
});

test('IP address never reaches storage or GitHub calls', async () => {
  const { ledger, gh, storage } = setup();
  await submit(ledger, report({ id: id(1) }));
  const dump =
    JSON.stringify([...storage.map]) + JSON.stringify(gh.calls.map((c) => [c.url, c.init.body]));
  assert.ok(!dump.includes('203.0.113.9'));
});

test('free text is never published; known messages are', async () => {
  const { ledger, gh } = setup();
  await submit(ledger, report({ id: id(1), message: 'call Maria on 555 0100' }));
  await submit(ledger, report({ id: id(2), message: 'another free text' }));
  await submit(ledger, report({ id: id(3), message: oob(1, 2) }));
  assert.equal(gh.issues.length, 2);
  assert.match(gh.issues[0].body, /message: message omitted\n/);
  assert.match(gh.issues[1].body, /message: index out of bounds/);
});

test('hourly cap of new issues; the next hour opens again and repeats still count', async () => {
  const { ledger, gh, clock } = setup({ HOURLY_LIMIT: '2' });
  const send = (n, place) =>
    submit(ledger, report({ id: id(n), place: `dep:${place}`, kind: 'startup' }));
  assert.equal((await send(1, 'a')).code, 202);
  assert.equal((await send(2, 'b')).code, 202);
  assert.equal((await send(3, 'c')).code, 429);
  assert.equal((await send(4, 'a')).code, 202);
  clock.t += 3_600_000;
  assert.equal((await send(3, 'c')).code, 202);
  assert.equal(gh.issues.length, 3);
});

test('while GitHub fails the attempts run out, so storage and queue stay bounded', async () => {
  const { ledger, gh, storage } = setup({ HOURLY_LIMIT: '2' });
  gh.failAll = true;
  for (let i = 1; i <= 5; i += 1) {
    await submit(ledger, report({ id: id(i), place: `dep:x${i}`, kind: 'startup' }));
  }
  assert.equal([...storage.map.keys()].filter((k) => k.startsWith('sig:')).length, 2);
});

test('a dependency place is accepted and stays out of the title', async () => {
  const { gh, ledger } = setup();
  await submit(ledger, report({ id: id(1), place: 'dep:some-words-here', kind: 'startup' }));
  assert.match(gh.issues[0].title, /^\[startup\] crash report [0-9a-f]{8}$/);
  assert.ok(gh.issues[0].body.includes('place: dep:some-words-here'));
});

import { readdirSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
import { contract, report } from './helpers.mjs';
import { validateReport } from '../src/validate.mjs';

for (const { name, report } of contract.valid) {
  test(`valid: ${name}`, () => assert.equal(validateReport(report), true));
}
for (const { name, report } of contract.invalid) {
  test(`invalid: ${name}`, () => assert.equal(validateReport(report), false));
}
test('every valid example fits the size limit', () => {
  for (const { report } of contract.valid) {
    assert.ok(Buffer.byteLength(JSON.stringify(report)) <= contract.maxBodyBytes);
  }
});

test('only places of real project folders are accepted', () => {
  const crates = readdirSync(new URL('../../../crates', import.meta.url));
  assert.ok(crates.length > 0);
  for (const name of crates) {
    assert.equal(validateReport(report({ place: `crates/${name}/src/lib.rs:1` })), true, name);
  }
  assert.equal(validateReport(report({ place: 'src-tauri/src/main.rs:1' })), true);
  for (const place of [
    'crates/any-words-here.rs:1',
    'crates/any-words-here/src/lib.rs:1',
    'crates/cli.rs:1',
    'crates/cli-and-more/src/lib.rs:1',
    'src-tauri.rs:1',
  ]) {
    assert.equal(validateReport(report({ place })), false, place);
  }
});

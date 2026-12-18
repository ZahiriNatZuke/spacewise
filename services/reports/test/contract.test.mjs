import test from 'node:test';
import assert from 'node:assert/strict';
import { contract } from './helpers.mjs';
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

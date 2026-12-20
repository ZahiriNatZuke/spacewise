// Run: node --test scripts/release/verify-signature.test.mjs
import assert from 'node:assert/strict';
import test from 'node:test';

import { signedFileName, verifySignature } from './verify-signature.mjs';

// A real signature made by the pinned `cargo-tauri signer sign` (tauri-cli 2.13.0) with a
// throwaway key generated for this test: the format the release produces, not one built here.
const PUB =
  'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDM5RjZEQjNENjJDRDU3MzQKUldRMFY4MWlQZHYyT1dPUlJjZndNOUxMMFFyOUw4SittOG0zL3FWV1QwRktucVBYSFczUzBZVDAK';
const SIG =
  'dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRMFY4MWlQZHYyT1JXRDc2U1g1MFVET1pUTnlaakY3Z3hmVTdhN29VRzF0eDlxVEVoVCtSSzg2bGNuOGcvazlCWHJHRDI2bFdCSFNSWUZCQ3crZEkyZWwwOHNsVUlnUVFBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NzIwMjU2CWZpbGU6U3BhY2V3aXNlLTkuOS45LXBvcnRhYmxlLXg2NC56aXAKZ2k0Z29WUmo1SXNGUGxXK0VJaDNQZWJvRVYxNUp6V3A0KzlISFhoRGsrM1BWMW53d0hZUmFxeWxESEF5cGtHU3BnSW9aR0RDdkZXSElnMGJncm40REE9PQo=';
const BYTES = Buffer.from('not a real zip, only bytes to sign\n');
// The updater key of the app: another key, so the sample must not verify against it.
const OTHER_PUB =
  'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDE3QjBBREFFMzQ4M0RBNUEKUldSYTJvTTBycTJ3RjR1ZFplUDZGeEEyc1dsQVdKa1NmMzlySWtFRW02cFJvZjB4UG9haDFiZ3UK';

test('a signature of the pinned signer verifies and names its file', () => {
  const comment = verifySignature(BYTES, SIG, PUB);
  assert.equal(signedFileName(comment), 'Spacewise-9.9.9-portable-x64.zip');
  assert.match(comment, /^timestamp:\d+\tfile:/);
});

test('altered bytes are refused', () => {
  const altered = Buffer.from(BYTES);
  altered[0] ^= 1;
  assert.throws(() => verifySignature(altered, SIG, PUB), /does not match the file/);
});

test('another key is refused', () => {
  assert.throws(() => verifySignature(BYTES, SIG, OTHER_PUB), /another key/);
});

test('an altered trusted comment is refused', () => {
  const text = Buffer.from(SIG, 'base64').toString('utf8');
  const forged = Buffer.from(text.replace('9.9.9', '9.9.8'), 'utf8').toString('base64');
  assert.throws(() => verifySignature(BYTES, forged, PUB), /trusted comment was altered/);
});

test('text that is not a signature is refused', () => {
  assert.throws(() => verifySignature(BYTES, Buffer.from('hello').toString('base64'), PUB));
  assert.throws(() => verifySignature(BYTES, SIG, Buffer.from('hello').toString('base64')));
});

test('a comment without a file names none', () => {
  assert.equal(signedFileName('timestamp:1'), null);
});

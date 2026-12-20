#!/usr/bin/env node
// Checks an updater signature (`.sig` of `tauri signer sign`, minisign format) against the public
// key the app carries in `src-tauri/tauri.conf.json`, before a release is published: a signature
// made with another key, of another file or of altered bytes stops the release here instead of
// reaching users as an update the app refuses. The same checks as `portable_update::verify_package`
// in the app. No dependencies: Ed25519 and BLAKE2b-512 come from Node.
// Use: node scripts/release/verify-signature.mjs <file> [<file>...]   (each needs `<file>.sig`)
// Exit: 0 when every signature is good, 1 otherwise.

import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { basename, join } from 'node:path';

// DER prefix of an Ed25519 public key (RFC 8410): the 32 raw bytes follow.
const ED25519_SPKI = Buffer.from('302a300506032b6570032100', 'hex');

function publicKey(raw) {
  return createPublicKey({
    key: Buffer.concat([ED25519_SPKI, raw]),
    format: 'der',
    type: 'spki',
  });
}

/** `{ keyId, key }` of the base64 text stored in `plugins.updater.pubkey`. */
export function parsePublicKey(b64) {
  const lines = Buffer.from(b64.trim(), 'base64').toString('utf8').split(/\r?\n/);
  const body = Buffer.from(lines[1] ?? '', 'base64');
  if (body.length !== 42 || body.subarray(0, 2).toString('latin1') !== 'Ed') {
    throw new Error('the public key is not a minisign Ed25519 key');
  }
  return { keyId: body.subarray(2, 10), key: publicKey(body.subarray(10)) };
}

/**
 * Verifies `bytes` against the base64 text of a `.sig`. Returns the trusted comment.
 * Throws when the key, the bytes or the comment do not match.
 */
export function verifySignature(bytes, sigB64, pubkeyB64) {
  const { keyId, key } = parsePublicKey(pubkeyB64);
  const lines = Buffer.from(sigB64.trim(), 'base64').toString('utf8').split(/\r?\n/);
  const body = Buffer.from(lines[1] ?? '', 'base64');
  const prefix = 'trusted comment: ';
  if (body.length !== 74 || !(lines[2] ?? '').startsWith(prefix)) {
    throw new Error('the signature is not in minisign format');
  }
  const algorithm = body.subarray(0, 2).toString('latin1');
  if (algorithm !== 'ED' && algorithm !== 'Ed') {
    throw new Error(`unknown signature algorithm ${JSON.stringify(algorithm)}`);
  }
  if (!body.subarray(2, 10).equals(keyId)) {
    throw new Error('the signature was made with another key');
  }
  const signature = body.subarray(10);
  // `ED`: the signature is over the BLAKE2b-512 of the file; `Ed` (legacy): over the file.
  const signed = algorithm === 'ED' ? createHash('blake2b512').update(bytes).digest() : bytes;
  if (!verify(null, signed, key, signature)) {
    throw new Error('the signature does not match the file');
  }
  const comment = lines[2].slice(prefix.length);
  const global = Buffer.from(lines[3] ?? '', 'base64');
  if (
    global.length !== 64 ||
    !verify(null, Buffer.concat([signature, Buffer.from(comment, 'utf8')]), key, global)
  ) {
    throw new Error('the trusted comment was altered');
  }
  return comment;
}

/** The `file:` field of a trusted comment (`timestamp:…\tfile:…`), or `null`. */
export function signedFileName(comment) {
  const field = comment.split('\t').find((f) => f.startsWith('file:'));
  return field === undefined ? null : field.slice('file:'.length);
}

function main(files) {
  if (files.length === 0) {
    console.error('Use: node scripts/release/verify-signature.mjs <file> [<file>...]');
    return 1;
  }
  const conf = JSON.parse(
    readFileSync(join(import.meta.dirname, '..', '..', 'src-tauri', 'tauri.conf.json'), 'utf8'),
  );
  const pubkey = conf.plugins.updater.pubkey;
  let failed = 0;
  for (const file of files) {
    try {
      const comment = verifySignature(
        readFileSync(file),
        readFileSync(`${file}.sig`, 'utf8'),
        pubkey,
      );
      if (signedFileName(comment) !== basename(file)) {
        throw new Error(`the signature names another file: ${JSON.stringify(comment)}`);
      }
      console.log(`OK ${basename(file)}: signed with the updater key of tauri.conf.json`);
    } catch (error) {
      failed += 1;
      console.error(`FAIL ${basename(file)}: ${error.message}`);
    }
  }
  return failed === 0 ? 0 : 1;
}

if (process.argv[1] && import.meta.filename === process.argv[1]) {
  process.exit(main(process.argv.slice(2)));
}

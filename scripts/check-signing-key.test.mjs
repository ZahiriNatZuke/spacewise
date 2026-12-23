// Run: node --test scripts/check-signing-key.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';

import { findingsOf } from './check-signing-key.mjs';

const SIGN_STEP = `      - name: Sign
        env:
          TAURI_SIGNING_PRIVATE_KEY: \${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}
        run: ./signer/cargo-tauri signer sign file`;
const FETCH_STEP = `      - name: Fetch the signer
        run: |
          curl --output signer.tgz "$URL"
          echo "$SHA  signer.tgz" | sha256sum --check --strict -`;

/** A workflow with a build job and a signing job whose steps are `steps`. */
function workflow(steps, { jobEnv = '', rootEnv = '' } = {}) {
  return `name: release
${rootEnv}
jobs:
  build:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@0000000000000000000000000000000000000000
      - run: pnpm install --frozen-lockfile
      - run: pnpm tauri build
  sign:
    needs: build
    runs-on: ubuntu-latest
${jobEnv}
    steps:
      - uses: actions/download-artifact@0000000000000000000000000000000000000000
${steps}
`;
}

test('the release workflow of the repository holds', () => {
  const text = readFileSync(
    join(import.meta.dirname, '..', '.github', 'workflows', 'release.yml'),
    'utf8',
  );
  assert.deepEqual(findingsOf('release.yml', text), []);
  // The check is not vacuous: the key is there, in a job of its own.
  assert.match(text, /TAURI_SIGNING_PRIVATE_KEY/);
});

test('a clean signing job holds', () => {
  assert.deepEqual(findingsOf('w.yml', workflow(`${FETCH_STEP}\n${SIGN_STEP}`)), []);
});

test('a build job without the key may install and build', () => {
  const text = workflow(`${FETCH_STEP}\n${SIGN_STEP}`);
  assert.equal(
    findingsOf('w.yml', text).some((f) => f.includes('«build»')),
    false,
  );
});

for (const [what, step] of [
  ['a checkout', '      - uses: actions/checkout@0000000000000000000000000000000000000000'],
  ['a setup action', '      - uses: actions/setup-node@0000000000000000000000000000000000000000'],
  ['pnpm', '      - run: pnpm install --frozen-lockfile'],
  ['the signer of node_modules', '      - run: pnpm tauri signer sign file'],
  ['npx', '      - run: npx something'],
  ['a script of the repository', '      - run: node scripts/release/make-release-files.mjs'],
  ['cargo', '      - run: cargo build --release'],
]) {
  test(`${what} in the signing job is refused, in any step of it`, () => {
    const findings = findingsOf('w.yml', workflow(`${step}\n${FETCH_STEP}\n${SIGN_STEP}`));
    assert.equal(findings.length, 1, findings.join('\n'));
    assert.match(findings[0], /«sign»/);
  });
}

test('a signing job that does not check the hash of its signer is refused', () => {
  const findings = findingsOf('w.yml', workflow(SIGN_STEP));
  assert.equal(findings.length, 1);
  assert.match(findings[0], /SHA-256/);
});

test('the key in the env of the job or of the workflow is refused', () => {
  const key = 'TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}';
  const inJob = findingsOf(
    'w.yml',
    workflow(`${FETCH_STEP}\n${SIGN_STEP}`, { jobEnv: `    env:\n      ${key}` }),
  );
  assert.equal(inJob.length, 1);
  assert.match(inJob[0], /env of the job/);
  const inRoot = findingsOf(
    'w.yml',
    workflow(`${FETCH_STEP}\n${SIGN_STEP}`, { rootEnv: `env:\n  ${key}` }),
  );
  assert.equal(inRoot.length, 1);
  assert.match(inRoot[0], /env of the workflow/);
});

test('the key in the job that builds is refused', () => {
  const text = `name: release
jobs:
  build:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@0000000000000000000000000000000000000000
      - run: pnpm install --frozen-lockfile
${SIGN_STEP}
`;
  const findings = findingsOf('w.yml', text);
  assert.ok(findings.length >= 3, findings.join('\n'));
});

// A job that does not name the key still gets every secret through these forms.
for (const [what, line] of [
  ['toJSON(secrets)', '    env:\n      ALL: ${{ toJSON(secrets) }}'],
  ['tojson( secrets ) in another case', '    env:\n      ALL: ${{ tojson( secrets ) }}'],
  ['toJSON(secrets.*)', '    env:\n      ALL: ${{ toJSON(secrets.*) }}'],
  ['secrets: inherit', '    uses: ./.github/workflows/other.yml\n    secrets: inherit'],
  ['a quoted secrets: inherit', "    uses: ./.github/workflows/other.yml\n    secrets: 'inherit'"],
]) {
  test(`${what} is refused in a job that does not name the key`, () => {
    const findings = findingsOf('w.yml', `name: ci\njobs:\n  other:\n${line}\n`);
    assert.equal(findings.length, 1, findings.join('\n'));
    assert.match(findings[0], /every secret/);
  });
}

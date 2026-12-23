// The documents tell people to hash the file they downloaded, so the installer they name has to be
// the one the release publishes (REQ-053).
// Run: node --test scripts/release/installer-name.test.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const root = join(import.meta.dirname, '..', '..');
const read = (file) => readFileSync(join(root, file), 'utf8');
const { productName, version } = JSON.parse(read('src-tauri/tauri.conf.json'));

/** The installer name in the release files `make-release-files.mjs` writes for this version. */
function publishedInstaller() {
  const out = mkdtempSync(join(tmpdir(), 'spacewise-release-'));
  try {
    // The name `tauri build` gives the NSIS installer of a 64-bit build.
    const built = `${productName}_${version}_x64-setup.exe`;
    const portable = `${productName}-${version}-portable-x64.zip`;
    for (const name of [built, `${built}.sig`, portable, `${portable}.sig`]) {
      writeFileSync(join(out, name), 'fixture');
    }
    writeFileSync(join(out, 'sbom-npm.json'), '{"components":[]}');
    writeFileSync(join(out, 'cargo-metadata.json'), '{"packages":[]}');
    const script = join(import.meta.dirname, 'make-release-files.mjs');
    const run = spawnSync(process.execPath, [script], {
      encoding: 'utf8',
      timeout: 60_000,
      env: { ...process.env, OUT_DIR: out, RUNNER_TEMP: out, TAG: `v${version}`, REPO: 'o/r' },
    });
    assert.equal(run.status, 0, run.stderr);
    const latest = JSON.parse(readFileSync(join(out, 'latest.json'), 'utf8'));
    return latest.platforms['windows-x86_64'].url.split('/').at(-1);
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

test('the documents name the installer that the release publishes', () => {
  const published = publishedInstaller().replace(version, '<version>');
  const wrong = [];
  for (const file of ['README.md', 'README.es.md', 'docs/signing.en.md', 'docs/signing.es.md']) {
    const names = read(file).match(/Spacewise[-_](?:<[^>\s]+>|[\w.-])*setup[\w.-]*\.exe/g) ?? [];
    assert.ok(names.length > 0, `${file} names no installer`);
    for (const name of names) {
      const normalised = name.replace(/<versi[oó]n>|\d+\.\d+\.\d+/, '<version>');
      if (normalised !== published) wrong.push(`${file}: ${name}`);
    }
  }
  assert.deepEqual(wrong, [], `the release publishes ${published}`);
});

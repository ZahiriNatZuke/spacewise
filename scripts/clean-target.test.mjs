// Pruebas de clean-target.mjs sobre carpetas temporales.
// Ejecutar: node --test scripts/clean-target.test.mjs
import assert from 'node:assert/strict';
import { linkSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { test } from 'node:test';
import { folderSize, incrementalFolders, oldInstallers } from './clean-target.mjs';

function tempFolder(t) {
  const dir = mkdtempSync(join(tmpdir(), 'clean-target-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test('folderSize cuenta una vez los hardlinks y da 0 si no hay carpeta', (t) => {
  const dir = tempFolder(t);
  mkdirSync(join(dir, 'sub'));
  writeFileSync(join(dir, 'a.bin'), Buffer.alloc(1000));
  linkSync(join(dir, 'a.bin'), join(dir, 'sub', 'b.bin'));
  writeFileSync(join(dir, 'sub', 'c.bin'), Buffer.alloc(500));
  assert.equal(folderSize(dir), 1500);
  assert.equal(folderSize(join(dir, 'no-existe')), 0);
});

test('oldInstallers elige solo los ficheros de otras versiones', (t) => {
  const dir = tempFolder(t);
  const nsis = join(dir, 'release', 'bundle', 'nsis');
  mkdirSync(nsis, { recursive: true });
  for (const name of [
    'Spacewise_0.2.1_x64-setup.exe',
    'Spacewise_0.2.1_x64-setup.exe.sig',
    'Spacewise-0.2.1-portable-x64.zip',
    'Spacewise_0.3.0_x64-setup.exe',
    'Spacewise-0.3.0-portable-x64.zip',
    'otro-0.2.1-fichero.txt',
  ]) {
    writeFileSync(join(nsis, name), 'x');
  }
  assert.deepEqual(
    oldInstallers(dir, '0.3.0')
      .map((f) => basename(f))
      .sort(),
    [
      'Spacewise-0.2.1-portable-x64.zip',
      'Spacewise_0.2.1_x64-setup.exe',
      'Spacewise_0.2.1_x64-setup.exe.sig',
    ],
  );
  assert.deepEqual(oldInstallers(join(dir, 'no-existe'), '0.3.0'), []);
});

test('incrementalFolders encuentra la de cada perfil y nada más', (t) => {
  const dir = tempFolder(t);
  mkdirSync(join(dir, 'debug', 'incremental'), { recursive: true });
  mkdirSync(join(dir, 'release', 'incremental'), { recursive: true });
  mkdirSync(join(dir, 'debug', 'build', 'incremental'), { recursive: true });
  assert.deepEqual(incrementalFolders(dir).sort(), [
    join(dir, 'debug', 'incremental'),
    join(dir, 'release', 'incremental'),
  ]);
});

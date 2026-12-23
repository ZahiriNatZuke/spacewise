#!/usr/bin/env node
// Ejecuta cada check-*.mjs contra sus fixtures: los "good" deben pasar (código 0) y los "bad*"
// deben fallar (código 1). Un check que no detecta su fixture hace fallar esta prueba.
// Uso: node scripts/fixtures/run.mjs

import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

const scriptsDir = join(import.meta.dirname, '..');
const fixturesDir = import.meta.dirname;

const cases = [
  ['check-exact-versions.mjs', 'exact-versions/good', 0],
  ['check-exact-versions.mjs', 'exact-versions/bad-caret', 1],
  ['check-exact-versions.mjs', 'exact-versions/bad-cargo', 1],
  ['check-exact-versions.mjs', 'exact-versions/bad-app-version', 1],
  ['check-exact-versions.mjs', 'exact-versions/bad-crate', 1],
  ['check-exact-versions.mjs', 'exact-versions/bad-crate-target', 1],
  ['check-exact-versions.mjs', 'exact-versions/bad-crate-table', 1],
  ['check-i18n-keys.mjs', 'i18n/good', 0],
  ['check-i18n-keys.mjs', 'i18n/bad', 1],
  ['check-i18n-keys.mjs', 'i18n/bad-retired-word', 1],
  ['check-i18n-keys.mjs', 'i18n/good-plural', 0],
  ['check-i18n-keys.mjs', 'i18n/bad-plural', 1],
  ['check-i18n-keys.mjs', 'i18n/bad-plural-mismatch', 1],
  ['check-i18n-keys.mjs', 'i18n/bad-params', 1],
  ['check-i18n-keys.mjs', 'i18n/bad-untranslated', 1],
  ['check-personal-paths.mjs', 'personal-paths/good', 0],
  ['check-personal-paths.mjs', 'personal-paths/bad', 1],
  ['check-workflows.mjs', 'workflows/good', 0],
  ['check-workflows.mjs', 'workflows/bad-uses', 1],
  ['check-workflows.mjs', 'workflows/bad-no-permissions', 1],
  ['check-workflows.mjs', 'workflows/bad-write', 1],
  ['check-workflows.mjs', 'workflows/bad-pull-request-target', 1],
  ['check-workflows.mjs', 'workflows/bad-quoted-key', 1],
  ['check-workflows.mjs', 'workflows/bad-inline-step', 1],
  ['check-workflows.mjs', 'workflows/bad-inline-steps', 1],
  ['check-workflows.mjs', 'workflows/good-known-tools', 0],
  ['check-workflows.mjs', 'workflows/bad-known-tools', 1],
  ['check-signing-key.mjs', 'signing-key/good', 0],
  ['check-signing-key.mjs', 'signing-key/bad-job-env', 1],
  ['check-signing-key.mjs', 'signing-key/bad-workflow-env', 1],
  ['check-signing-key.mjs', 'signing-key/bad-build-step', 1],
  ['check-signing-key.mjs', 'signing-key/bad-install-step', 1],
  ['check-signing-key.mjs', 'signing-key/bad-cargo-step', 1],
  ['check-signing-key.mjs', 'signing-key/bad-no-hash', 1],
  ['check-signing-key.mjs', 'signing-key/bad-checkout', 1],
  ['check-signing-key.mjs', 'signing-key/bad-tojson', 1],
  ['check-signing-key.mjs', 'signing-key/bad-inherit', 1],
  ['check-unsafe.mjs', 'unsafe/good', 0],
  ['check-unsafe.mjs', 'unsafe/bad', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/good', 0],
  ['check-nsis-exec.mjs', 'nsis-exec/bad', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/bad-data-missing', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/bad-data-late', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/bad-data-update', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/bad-data-recursive', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/bad-tasks-hook', 1],
  ['check-nsis-exec.mjs', 'nsis-exec/bad-wait-missing', 1],
];

// Nombre de usuario ficticio: los checks lo leen del entorno y no debe aparecer en los ficheros.
const env = { ...process.env, USERNAME: 'fixture-usuario-x' };
let failed = 0;

for (const [script, fixture, expected] of cases) {
  const r = spawnSync(process.execPath, [join(scriptsDir, script), join(fixturesDir, fixture)], {
    encoding: 'utf8',
    env,
    timeout: 60_000,
  });
  const ok = r.status === expected;
  if (!ok) failed++;
  const label = `${script} sobre ${fixture} (esperado ${expected === 0 ? 'pasar' : 'fallar'})`;
  console.log(`${ok ? 'OK  ' : 'FAIL'} ${label}`);
  if (!ok) console.log(`     código ${r.status}\n${(r.stdout + r.stderr).trimEnd()}`);
}

if (failed > 0) {
  console.error(`${failed} caso(s) de fixture no cumplen.`);
  process.exit(1);
}
console.log(`Todos los fixtures (${cases.length}) se comportan como se espera.`);

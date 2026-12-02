#!/usr/bin/env node
// Elige la versión de Node cuyo `npm` incluido está en la tabla de hashes (job `node-zip-npm`).
// Lee https://nodejs.org/dist/index.json (campo `npm` de cada versión), se queda con la más
// reciente de la rama indicada cuyo npm está en la variante `npm-node` de `crates/cleaner/data/known-tools.json` y la escribe
// en GITHUB_OUTPUT como `version=vX.Y.Z` (o en la salida estándar). Sin coincidencia: falla.
// Uso: node scripts/known-tools/pick-node-zip.mjs [rama=24]

import { appendFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const branch = process.argv[2] ?? '24';
const table = JSON.parse(
  readFileSync(join(import.meta.dirname, '../../crates/cleaner/data/known-tools.json'), 'utf8'),
);
// El zip trae su propia variante del npm (`npm-node`): solo esa se verifica byte a byte.
const known = new Set(Object.keys(table.tools?.['npm-node'] ?? {}));

const res = await fetch('https://nodejs.org/dist/index.json');
if (!res.ok) throw new Error(`index.json: HTTP ${res.status}`);
const releases = await res.json();

const pick = releases.find((r) => r.version.startsWith(`v${branch}.`) && known.has(r.npm));
if (!pick) {
  console.error(
    `Ninguna versión de Node ${branch}.x trae un npm de la variante npm-node de la tabla (${[...known]}).`,
  );
  process.exit(1);
}
console.log(`Node ${pick.version} con npm ${pick.npm}`);
if (process.env.GITHUB_OUTPUT)
  appendFileSync(process.env.GITHUB_OUTPUT, `version=${pick.version}\n`);

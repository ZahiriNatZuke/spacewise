#!/usr/bin/env node
// Genera los ficheros de la release que no produce `tauri build` (T35):
// latest.json (REQ-046/REQ-058), SHA256SUMS, sbom.cdx.json (CycloneDX de Cargo y npm) y las notas.
// Entorno: OUT_DIR (ya contiene el instalador y su .sig, y el zip portable y su .sig, REQ-079), RUNNER_TEMP (sbom-npm.json y
// cargo-metadata.json), TAG, REPO. Sin dependencias.
// Salida: 0 si va bien, 1 si falta algo.

import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

function need(name) {
  const v = process.env[name];
  if (!v) {
    console.error(`Falta la variable ${name}`);
    process.exit(1);
  }
  return v;
}

const outDir = need('OUT_DIR');
const tmp = need('RUNNER_TEMP');
const tag = need('TAG');
const repo = need('REPO');
const version = tag.replace(/^v/, '');

const files = readdirSync(outDir);
const setup = files.filter((f) => f.endsWith('-setup.exe'));
if (setup.length !== 1) {
  console.error(`Se esperaba un instalador y hay ${setup.length}`);
  process.exit(1);
}
const setupName = setup[0];
// El updater de la app solo acepta https en dominios de GitHub (updater.rs, validate_url).
const url = `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(setupName)}`;

// Zip portable (REQ-079): con su firma .sig de la clave del updater. Entra en SHA256SUMS con el resto.
// No va en latest.json: la portable no se actualiza sola.
const portableName = `Spacewise-${version}-portable-x64.zip`;
if (!files.includes(portableName)) {
  console.error(`Falta el zip portable ${portableName}`);
  process.exit(1);
}
if (files.filter((f) => f.endsWith('-portable-x64.zip')).length !== 1) {
  console.error('Debe haber exactamente un zip portable');
  process.exit(1);
}
if (!readFileSync(join(outDir, `${portableName}.sig`), 'utf8').trim()) {
  console.error('El .sig del zip portable falta o está vacío');
  process.exit(1);
}
const signature = readFileSync(join(outDir, `${setupName}.sig`), 'utf8').trim();
if (!signature) {
  console.error('El .sig del updater está vacío');
  process.exit(1);
}

writeFileSync(
  join(outDir, 'latest.json'),
  `${JSON.stringify(
    {
      version,
      notes: `Spacewise ${version}`,
      pub_date: new Date().toISOString(),
      platforms: { 'windows-x86_64': { signature, url } },
    },
    null,
    2,
  )}\n`,
);

// SBOM: componentes de npm (pnpm sbom) + paquetes de Cargo (cargo metadata).
function readJson(name) {
  // Out-File -Encoding utf8 de PowerShell 7 no añade BOM, pero se tolera por si acaso.
  return JSON.parse(readFileSync(join(tmp, name), 'utf8').replace(/^\uFEFF/, ''));
}
const npm = readJson('sbom-npm.json');
const cargo = readJson('cargo-metadata.json');
const cargoComponents = cargo.packages
  .filter((p) => p.source !== null) // los crates del workspace no son dependencias
  .map((p) => ({
    type: 'library',
    name: p.name,
    version: p.version,
    purl: `pkg:cargo/${p.name}@${p.version}`,
    ...(p.license ? { licenses: [{ expression: p.license }] } : {}),
  }));
writeFileSync(
  join(outDir, 'sbom.cdx.json'),
  `${JSON.stringify(
    {
      bomFormat: 'CycloneDX',
      specVersion: npm.specVersion ?? '1.5',
      version: 1,
      metadata: { component: { type: 'application', name: 'spacewise', version } },
      components: [...(npm.components ?? []), ...cargoComponents],
    },
    null,
    2,
  )}\n`,
);

// SHA256SUMS de todo lo que se sube (menos el propio SHA256SUMS y las notas).
const toHash = readdirSync(outDir)
  .filter((f) => f !== 'SHA256SUMS' && f !== 'RELEASE_NOTES.md')
  .sort();
writeFileSync(
  join(outDir, 'SHA256SUMS'),
  toHash
    .map(
      (f) =>
        `${createHash('sha256')
          .update(readFileSync(join(outDir, f)))
          .digest('hex')}  ${f}`,
    )
    .join('\n') + '\n',
);

writeFileSync(
  join(outDir, 'RELEASE_NOTES.md'),
  [
    `# Spacewise ${version}`,
    '',
    '**Sin firma Authenticode de producción.** Este instalador no lleva firma Authenticode',
    '(REQ-045 sigue pendiente de la firma de producción con Azure Artifact Signing), así que',
    'Windows SmartScreen puede avisar al ejecutarlo. Solo lleva la firma del updater (`.sig`),',
    'que la propia app comprueba antes de instalar una actualización.',
    '',
    `La versión portable (\`${portableName}\`) lleva los mismos programas y su propia firma (\`.sig\`),`,
    'pero no programa tareas ni se actualiza sola: descomprímela en una carpeta propia y vacía y lee el `LEEME.txt`.',
    '',
    'Comprueba la descarga con `SHA256SUMS`. `sbom.cdx.json` es el inventario de dependencias',
    '(CycloneDX, Cargo y npm).',
    '',
  ].join('\n'),
);
console.log(`OK: latest.json, SHA256SUMS, sbom.cdx.json y RELEASE_NOTES.md en ${outDir}`);

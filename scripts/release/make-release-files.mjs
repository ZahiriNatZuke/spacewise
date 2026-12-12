#!/usr/bin/env node
// Genera los ficheros de la release que no produce `tauri build` (T35):
// latest.json (REQ-046/REQ-058), SHA256SUMS, sbom.cdx.json (CycloneDX de Cargo y npm) y las notas.
// Entorno: OUT_DIR (ya contiene el instalador y su .sig, y el zip portable y su .sig, REQ-079), RUNNER_TEMP (sbom-npm.json y
// cargo-metadata.json), TAG, REPO. Sin dependencias.
// Salida: 0 si va bien, 1 si falta algo.

import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { extractSection } from './changelog.mjs';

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

// Notas de la versión: salen de su sección en CHANGELOG.md; si falta, la release no sale.
let changelogNotes;
try {
  changelogNotes = extractSection(
    readFileSync(join(import.meta.dirname, '..', '..', 'CHANGELOG.md'), 'utf8'),
    version,
  );
} catch (e) {
  console.error(e.message);
  process.exit(1);
}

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
// Va en latest.json fuera de `platforms` (REQ-101): la portable lo descarga, comprueba la firma con la
// clave del updater y cambia sus exe al arrancar; el plugin del instalador no lo ve.
const portableName = `Spacewise-${version}-portable-x64.zip`;
if (!files.includes(portableName)) {
  console.error(`Falta el zip portable ${portableName}`);
  process.exit(1);
}
if (files.filter((f) => f.endsWith('-portable-x64.zip')).length !== 1) {
  console.error('Debe haber exactamente un zip portable');
  process.exit(1);
}
const portableSignature = readFileSync(join(outDir, `${portableName}.sig`), 'utf8').trim();
if (!portableSignature) {
  console.error('El .sig del zip portable falta o está vacío');
  process.exit(1);
}
const portableUrl = `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(portableName)}`;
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
      notes: changelogNotes,
      pub_date: new Date().toISOString(),
      platforms: { 'windows-x86_64': { signature, url } },
      portable: { 'windows-x86_64': { signature: portableSignature, url: portableUrl } },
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
    changelogNotes,
    '',
    '## Downloads and signature',
    '',
    '**No production Authenticode signature.** The installer has no Authenticode signature',
    '(REQ-045 is still pending the production signature with Azure Artifact Signing), so',
    'Windows SmartScreen may show a warning when you run it. It only carries the updater signature',
    '(`.sig`), which the app itself checks before installing an update.',
    '',
    `The portable version (\`${portableName}\`) ships the same programs and its own signature (\`.sig\`),`,
    'and it can update itself after you confirm: unzip it into a folder of its own that is empty and read `README.txt`.',
    '',
    'Check your download with `SHA256SUMS`. `sbom.cdx.json` is the dependency inventory',
    '(CycloneDX, Cargo and npm).',
    '',
  ].join(String.fromCharCode(10)),
);
console.log(`OK: latest.json, SHA256SUMS, sbom.cdx.json y RELEASE_NOTES.md en ${outDir}`);

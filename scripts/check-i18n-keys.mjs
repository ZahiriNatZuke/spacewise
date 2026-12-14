#!/usr/bin/env node
// Paridad de claves i18n (REQ-037): src/i18n/es.json y src/i18n/en.json deben tener las mismas
// claves (con valor no vacío), y ninguna palabra retirada del vocabulario (REQ-027 de la 0.4). Si todavía no existe ninguno de los dos (T28), no hay nada que comparar.
// Uso: node scripts/check-i18n-keys.mjs [directorioRaiz]
// Salida: 0 si hay paridad, 1 si falta alguna clave, 2 si el uso es incorrecto.

import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const esPath = join(root, 'src', 'i18n', 'es.json');
const enPath = join(root, 'src', 'i18n', 'en.json');
const hasEs = existsSync(esPath);
const hasEn = existsSync(enPath);

if (!hasEs && !hasEn) {
  console.log(
    'AVISO check-i18n-keys: no existen src/i18n/es.json ni en.json todavía; nada que comparar.',
  );
  process.exit(0);
}
if (!hasEs || !hasEn) {
  console.error('FALLO check-i18n-keys: falta uno de los dos ficheros (es.json o en.json).');
  process.exit(1);
}

function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, 'utf8'));
  } catch (err) {
    console.error(`FALLO check-i18n-keys: ${path} no es JSON válido (${err.message})`);
    process.exit(1);
  }
}

// Aplana el objeto en claves con punto.
function flatten(obj, prefix = '', out = new Map()) {
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (v !== null && typeof v === 'object' && !Array.isArray(v)) {
      flatten(v, key, out);
    } else {
      out.set(key, v);
    }
  }
  return out;
}

const es = flatten(readJson(esPath));
const en = flatten(readJson(enPath));
const problems = [];

for (const key of es.keys()) {
  if (!en.has(key)) problems.push(`falta en en.json: ${key}`);
}
for (const key of en.keys()) {
  if (!es.has(key)) problems.push(`falta en es.json: ${key}`);
}
for (const [key, value] of [...es, ...en]) {
  if (typeof value !== 'string' || value.trim() === '')
    problems.push(`valor vacío o no textual: ${key}`);
}

// Un solo vocabulario (REQ-027): estas palabras ya tienen sustituta y no vuelven a la interfaz.
const RETIRED = {
  es: [
    [/\bescane\w*/iu, '«analizar» o «análisis»'],
    [/\bunidad(es)?\b/iu, '«disco»'],
    [/\bvol[uú]men(es)?\b/iu, '«disco»'],
    [/\bfichero(s)?\b/iu, '«archivo»'],
    [/\bspacewise\b(?!-)/u, '«Spacewise»'],
  ],
  en: [
    [/\banaly[sz]\w*/iu, '«scan»'],
    [/\bvolumes?\b/iu, '«drive»'],
    [/\bspacewise\b(?!-)/u, '«Spacewise»'],
  ],
};
/** La marca va en minúscula solo en la barra de título. */
const BRAND = 'app.name';
for (const [lang, entries] of [
  ['es', es],
  ['en', en],
]) {
  for (const [key, text] of entries) {
    if (key === BRAND || typeof text !== 'string') continue;
    for (const [word, instead] of RETIRED[lang]) {
      const found = text.match(word);
      if (found)
        problems.push(`palabra retirada en ${lang}.json: ${key}: «${found[0]}» → ${instead}`);
    }
  }
}

if (problems.length > 0) {
  console.error('FALLO check-i18n-keys:');
  for (const p of [...new Set(problems)]) console.error(`  - ${p}`);
  process.exit(1);
}
console.log(`OK check-i18n-keys: ${es.size} claves en es.json y en.json, en paridad.`);

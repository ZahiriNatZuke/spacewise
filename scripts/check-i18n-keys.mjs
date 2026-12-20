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

// Formas de plural que acepta `Intl.PluralRules`. Un objeto que trae `other` y solo formas de
// plural es UN mensaje con plural (`t('clave', { count })`), no un grupo de claves: `clave.one` no
// existe como clave. Un grupo con una clave `other` y otras (p. ej. `category.other`) sigue siendo grupo.
const PLURAL_FORMS = ['zero', 'one', 'two', 'few', 'many', 'other'];
const REQUIRED_FORMS = ['one', 'other'];

function isPlural(v) {
  return (
    v !== null &&
    typeof v === 'object' &&
    !Array.isArray(v) &&
    'other' in v &&
    Object.keys(v).every((form) => PLURAL_FORMS.includes(form))
  );
}

// Aplana el objeto en claves con punto; un mensaje con plural es una sola clave.
function flatten(obj, prefix = '', out = new Map()) {
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (isPlural(v)) {
      out.set(key, v);
    } else if (v !== null && typeof v === 'object' && !Array.isArray(v)) {
      flatten(v, key, out);
    } else {
      out.set(key, v);
    }
  }
  return out;
}

// Cada forma de un plural sale como texto; así la validación y las palabras retiradas ven todas.
function forms(value) {
  return isPlural(value) ? Object.entries(value) : [[null, value]];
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
for (const key of es.keys()) {
  if (en.has(key) && isPlural(es.get(key)) !== isPlural(en.get(key)))
    problems.push(`plural en un idioma y texto simple en el otro: ${key}`);
}
for (const [key, value] of [...es, ...en]) {
  if (isPlural(value)) {
    for (const form of REQUIRED_FORMS) {
      if (!(form in value)) problems.push(`falta la forma «${form}» del plural: ${key}`);
    }
  }
  for (const [form, text] of forms(value)) {
    if (typeof text !== 'string' || text.trim() === '')
      problems.push(`valor vacío o no textual: ${key}${form === null ? '' : `.${form}`}`);
  }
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
  for (const [key, value] of entries) {
    if (key === BRAND) continue;
    for (const [, text] of forms(value)) {
      if (typeof text !== 'string') continue;
      for (const [word, instead] of RETIRED[lang]) {
        const found = text.match(word);
        if (found)
          problems.push(`palabra retirada en ${lang}.json: ${key}: «${found[0]}» → ${instead}`);
      }
    }
  }
}

if (problems.length > 0) {
  console.error('FALLO check-i18n-keys:');
  for (const p of [...new Set(problems)]) console.error(`  - ${p}`);
  process.exit(1);
}
console.log(`OK check-i18n-keys: ${es.size} claves en es.json y en.json, en paridad.`);

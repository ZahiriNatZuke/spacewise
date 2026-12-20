#!/usr/bin/env node
// The interface texts of every language (REQ-037 and REQ-006 of 0.7): the same keys, the same
// `{parameters}` and the plural forms, nothing empty, no retired word and nothing left in English.
// The rules' texts (`docs/rules/rule-texts.<lang>.json`) have to cover every rule.
// Usage: node scripts/check-i18n-keys.mjs [root]
// Exit: 0 all right, 1 something is wrong.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const catalogs = join(root, 'src', 'i18n');
const langs = existsSync(catalogs)
  ? readdirSync(catalogs)
      .filter((name) => /^[a-z]{2}\.json$/.test(name))
      .map((name) => name.slice(0, 2))
  : [];
if (!langs.includes('es') || !langs.includes('en')) {
  console.error('FAIL check-i18n-keys: src/i18n/es.json and en.json are needed.');
  process.exit(1);
}

const problems = [];

function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, 'utf8'));
  } catch (err) {
    console.error(`FAIL check-i18n-keys: ${path} is not valid JSON (${err.message})`);
    process.exit(1);
  }
}

// An object with `other` and nothing but plural forms is ONE message (`t('key', { count })`), not a
// group of keys. A group with a key `other` among others (`category.other`) is still a group.
const PLURAL_FORMS = ['zero', 'one', 'two', 'few', 'many', 'other'];
const REQUIRED_FORMS = ['one', 'other'];

function isPlural(value) {
  return (
    value !== null &&
    typeof value === 'object' &&
    !Array.isArray(value) &&
    'other' in value &&
    Object.keys(value).every((form) => PLURAL_FORMS.includes(form))
  );
}

/** Dotted keys; a plural message is a single one. */
function flatten(node, prefix = '', out = new Map()) {
  for (const [name, value] of Object.entries(node)) {
    const key = prefix ? `${prefix}.${name}` : name;
    const group = value !== null && typeof value === 'object' && !Array.isArray(value);
    if (group && !isPlural(value)) flatten(value, key, out);
    else out.set(key, value);
  }
  return out;
}

const forms = (value) => (isPlural(value) ? Object.entries(value) : [['', value]]);
const at = (key, form) => (form === '' ? key : `${key}.${form}`);
const params = (value) =>
  [
    ...new Set(
      forms(value).flatMap(([, text]) =>
        [...String(text).matchAll(/\{(\w+)\}/g)].map((found) => found[1]),
      ),
    ),
  ]
    .sort()
    .join(', ');

const texts = new Map(
  langs.map((lang) => [lang, flatten(readJson(join(catalogs, `${lang}.json`)))]),
);
const en = texts.get('en');

for (const [lang, entries] of texts) {
  const file = `${lang}.json`;
  for (const key of en.keys()) if (!entries.has(key)) problems.push(`missing in ${file}: ${key}`);
  for (const [key, value] of entries) {
    if (!en.has(key)) problems.push(`only in ${file}: ${key}`);
    for (const [form, text] of forms(value)) {
      if (typeof text !== 'string' || text.trim() === '')
        problems.push(`empty or not a text in ${file}: ${at(key, form)}`);
    }
    if (isPlural(value)) {
      for (const form of REQUIRED_FORMS)
        if (!(form in value)) problems.push(`no «${form}» form in ${file}: ${key}`);
    }
    const base = en.get(key);
    if (base === undefined) continue;
    if (isPlural(base) !== isPlural(value))
      problems.push(`plural in one language and plain text in the other, ${file}: ${key}`);
    else if (params(base) !== params(value))
      problems.push(
        `parameters of ${file}: ${key}: {${params(value)}} instead of {${params(base)}}`,
      );
  }
}

// Nothing left in English: a sentence is never the same in two languages. Names, commands and
// short labels can be.
const SENTENCE = /\p{Ll}\p{L}* \p{L}+ \p{L}+/u;
const same = (text, english) => text === english && SENTENCE.test(text);
for (const [lang, entries] of texts) {
  if (lang === 'en') continue;
  for (const [key, value] of entries) {
    const base = en.get(key);
    if (base === undefined) continue;
    const english = new Map(forms(base));
    for (const [form, text] of forms(value))
      if (same(text, english.get(form)))
        problems.push(`still in English, ${lang}.json: ${at(key, form)}`);
  }
}

// One vocabulary (REQ-027 of 0.4): these words have a replacement and do not come back.
const RETIRED = {
  es: [
    [/\bescane\w*/iu, '«analizar» o «análisis»'],
    [/\bunidad(es)?\b/iu, '«disco»'],
    [/\bvol[uú]men(es)?\b/iu, '«disco»'],
    [/\bfichero(s)?\b/iu, '«archivo»'],
  ],
  en: [
    [/\banaly[sz]\w*/iu, '«scan»'],
    [/\bvolumes?\b/iu, '«drive»'],
  ],
  pt: [
    [/\bficheiros?\b/iu, '«arquivo»'],
    [/\breciclagem\b/iu, '«Lixeira»'],
    [/\becr[ãa]\b/iu, '«tela»'],
    [/\butilizador/iu, '«usuário»'],
  ],
  fr: [[/\bpoubelle\b/iu, '«Corbeille»']],
  it: [[/\bspazzatura\b/iu, '«Cestino»']],
};
const ANY = [[/\bspacewise\b(?!-)/u, '«Spacewise»']];
/** The brand is in lower case only in the title bar. */
const BRAND = 'app.name';
for (const [lang, entries] of texts) {
  for (const [key, value] of entries) {
    if (key === BRAND) continue;
    for (const [, text] of forms(value)) {
      for (const [word, instead] of [...(RETIRED[lang] ?? []), ...ANY]) {
        const found = String(text).match(word);
        if (found)
          problems.push(`retired word in ${lang}.json: ${key}: «${found[0]}» → ${instead}`);
      }
    }
  }
}

const rulesDir = join(root, 'docs', 'rules');
const seed = join(rulesDir, 'disk-rules-seed.json');
if (existsSync(seed)) {
  const rules = readJson(seed);
  const ids = new Set(rules.map((rule) => rule.id));
  for (const lang of langs.filter((code) => code !== 'es' && code !== 'en')) {
    const file = `rule-texts.${lang}.json`;
    const own = readJson(join(rulesDir, file));
    for (const id of Object.keys(own))
      if (!ids.has(id)) problems.push(`${file}: unknown rule ${id}`);
    for (const rule of rules) {
      for (const field of ['name', 'loss', 'steps']) {
        const english = rule[`${field}_en`];
        const text = own[rule.id]?.[field];
        if ((english === undefined) !== (text === undefined))
          problems.push(
            `${file}: ${rule.id}.${field} is ${text === undefined ? 'missing' : 'extra'}`,
          );
        else if (text !== undefined && (text.trim() === '' || same(text, english)))
          problems.push(`${file}: ${rule.id}.${field} is empty or still in English`);
      }
    }
  }
}

if (problems.length > 0) {
  console.error(`FAIL check-i18n-keys (${problems.length}):`);
  for (const problem of [...new Set(problems)]) console.error(`  - ${problem}`);
  process.exit(1);
}
console.log(
  `OK check-i18n-keys: ${en.size} keys in ${langs.length} languages (${langs.join(', ')}).`,
);

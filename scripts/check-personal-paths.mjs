#!/usr/bin/env node
// Datos personales en ficheros versionados (REQ-051): falla si un fichero contiene una ruta
// de perfil de Windows con un nombre de usuario real. Son válidos: %USERPROFILE%, <user>,
// Public, Default y los marcadores `usuario`, `user` y `…`. Además, busca literalmente el nombre de usuario del entorno (USERNAME),
// que nunca se escribe en este script.
// Uso: node scripts/check-personal-paths.mjs [directorioRaiz]
// Salida: 0 si no hay datos personales, 1 si los hay, 2 si el uso es incorrecto.

import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const SKIP_DIRS = new Set(['node_modules', 'target', '.git', 'dist', 'gen']);
// Marcadores genéricos: `usuario`/`user` en maquetas y textos de ejemplo, `…` en rutas recortadas.
const ALLOWED_NAMES = new Set(['public', 'default', 'usuario', 'user', '…']);
// Unidad + "Users" + nombre de perfil (con \ o /), sin distinguir mayúsculas.
const PROFILE_RE = /[A-Za-z]:[\\/]+users[\\/]+([^\\/\s"'`<>]+)/gi;

function walk(dir, rel) {
  const out = [];
  for (const e of readdirSync(join(dir, rel), { withFileTypes: true })) {
    const r = rel ? `${rel}/${e.name}` : e.name;
    if (e.isDirectory()) {
      if (!SKIP_DIRS.has(e.name)) out.push(...walk(dir, r));
    } else if (e.isFile()) {
      out.push(r);
    }
  }
  return out;
}

// Solo lo que se versionaría: ficheros rastreados o no ignorados. Sin git, recorrido de disco.
function listFiles(dir) {
  let names;
  try {
    names = execFileSync('git', ['-C', dir, 'ls-files', '-co', '--exclude-standard', '-z'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    })
      .split('\0')
      .filter(Boolean);
  } catch {
    names = walk(dir, '');
  }
  return names
    .map((p) => p.replaceAll('\\', '/'))
    .filter((p) => !p.startsWith('scripts/fixtures/'));
}

// Devuelve null en binarios (contienen NUL) para no escanearlos.
function readText(path) {
  const buf = readFileSync(path);
  if (buf.includes(0)) return null;
  return buf.toString('utf8');
}

const userName = (process.env.USERNAME ?? '').trim();
const hasUserName = userName.length >= 3;
const userNameRe = hasUserName ? new RegExp(escapeRe(userName), 'gi') : null;

function escapeRe(s) {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

const findings = [];

for (const file of listFiles(root)) {
  let text;
  try {
    text = readText(join(root, file));
  } catch {
    continue;
  }
  if (text === null) continue;
  const lines = text.split(/\r?\n/);
  lines.forEach((line, idx) => {
    for (const m of line.matchAll(PROFILE_RE)) {
      if (!ALLOWED_NAMES.has(m[1].toLowerCase())) {
        findings.push(`${file}:${idx + 1}: ruta de perfil con nombre de usuario real`);
      }
    }
    if (userNameRe && new RegExp(userNameRe.source, 'i').test(line)) {
      findings.push(`${file}:${idx + 1}: aparece el nombre de usuario del entorno`);
    }
  });
}

if (findings.length > 0) {
  console.error('FALLO check-personal-paths:');
  for (const f of findings) console.error(`  - ${f}`);
  process.exit(1);
}
console.log(
  `OK check-personal-paths: sin rutas de perfil reales en ficheros versionados${hasUserName ? ' (incluida la búsqueda del nombre del entorno)' : ' (USERNAME no definido: solo se buscan rutas)'}.`,
);

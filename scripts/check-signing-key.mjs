#!/usr/bin/env node
// La clave privada del updater (TAURI_SIGNING_PRIVATE_KEY) solo puede estar en el `env` de un paso
// que firma, nunca en el de un paso que ejecuta codigo de terceros ni en el del job o del workflow
// (hallazgo H1 de la auditoria). Reglas:
//  - la clave no aparece en el `env` raiz ni en el `env` de un job;
//  - un paso que lleva la clave no ejecuta `pnpm install`, `tauri build`, `vite`, `cargo build`,
//    `cargo test` (ni sus parientes cercanos).
// Analisis por lineas, con el mismo estilo de YAML simple que check-workflows.mjs.
// Uso: node scripts/check-signing-key.mjs [directorioRaiz]
// Salida: 0 si cumple, 1 si no cumple.

import { readFileSync, readdirSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const dir = join(root, '.github', 'workflows');
const KEY = /TAURI_SIGNING_PRIVATE_KEY/;
const FORBIDDEN =
  /\bpnpm\s+(?:install|i|add|build|test|dev|run|exec|dlx)\b|\bnpm\s+(?:install|ci|run|exec)\b|\bnpx\b|\btauri\s+build\b|\bvite\b|\bcargo\s+(?:build|test|check|clippy|run|install)\b/;

const files = existsSync(dir) ? readdirSync(dir).filter((n) => /\.ya?ml$/.test(n)) : [];
const findings = [];

for (const name of files) {
  const lines = readFileSync(join(dir, name), 'utf8').split(/\r?\n/);
  let steps = []; // { start, lines: [{ n, text }] }
  let current = null;
  const outside = []; // lineas con la clave fuera de un paso
  lines.forEach((raw, idx) => {
    if (/^\s*#/.test(raw) || raw.trim() === '') return;
    const text = raw.replace(/\s+#.*$/, '');
    const indent = /^ */.exec(text)[0].length;
    if (/^ {6}- /.test(text)) {
      current = { start: idx + 1, lines: [] };
      steps.push(current);
    } else if (indent < 6) {
      current = null;
    }
    if (current) current.lines.push({ n: idx + 1, text });
    else if (KEY.test(text)) outside.push({ n: idx + 1, text });
  });
  for (const o of outside) {
    findings.push(
      `${name}:${o.n}: la clave del updater esta en el env del job o del workflow, solo puede ir en el env de un paso que firma`,
    );
  }
  for (const s of steps) {
    if (!s.lines.some((l) => KEY.test(l.text))) continue;
    for (const l of s.lines) {
      if (/^\s*-?\s*(?:name|env):/.test(l.text)) continue;
      if (/^\s*[A-Z_]+:\s/.test(l.text) && !/^\s*run:/.test(l.text)) continue;
      if (FORBIDDEN.test(l.text)) {
        findings.push(
          `${name}:${l.n}: el paso que empieza en la linea ${s.start} lleva la clave del updater y ejecuta codigo de terceros (${l.text.trim()})`,
        );
      }
    }
  }
}

if (findings.length > 0) {
  console.error('FALLO check-signing-key:');
  for (const f of findings) console.error(`  - ${f}`);
  process.exit(1);
}
console.log(
  `OK check-signing-key: ${files.length} workflow(s), la clave del updater solo esta en pasos de firma.`,
);

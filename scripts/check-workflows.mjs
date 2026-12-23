#!/usr/bin/env node
// Reglas de los workflows de GitHub Actions (REQ-063):
//  - cada `uses:` remoto fijado por SHA de 40 caracteres (docker:// por digest sha256);
//  - cada workflow declara `permissions:` a nivel raíz;
//  - ningún permiso de escritura fuera del job `release`;
//  - sin `pull_request_target` (corre código ajeno con los permisos y secretos del repositorio);
//  - sin claves entre comillas ni YAML en línea (`- { ... }`, `steps: [...]`): este análisis no las
//    lee, así que se saltarían las reglas de arriba.
// Análisis por líneas, sin dependencias: el YAML de los workflows se mantiene en el estilo simple
// que este script entiende (claves con sangría de 2 espacios).
// Uso: node scripts/check-workflows.mjs [directorioRaiz]
// Salida: 0 si cumple, 1 si no cumple, 2 si el uso es incorrecto.

import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
const SKIP_DIRS = new Set(['node_modules', 'target', '.git', 'dist', 'gen']);
const RELEASE_JOB = 'release';
// Excepción acotada (T41): el job que abre el PR semanal de la tabla de hashes solo puede pedir
// estos permisos de escritura, y solo en ese workflow. `issues` es para avisar con un issue cuando
// el repositorio no deja que Actions cree el PR.
const PR_JOB_WRITES = new Map([
  ['known-tools.yml', { job: 'open-pr', perms: new Set(['contents', 'pull-requests', 'issues']) }],
]);
const SHA40 = /^[0-9a-f]{40}$/;
const DIGEST = /^sha256:[0-9a-f]{64}$/;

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

const workflows = listFiles(root).filter((p) => /^\.github\/workflows\/[^/]+\.ya?ml$/.test(p));

if (workflows.length === 0) {
  console.log('AVISO check-workflows: no hay workflows en .github/workflows.');
  process.exit(0);
}

const BLOCK_SCALAR = /:\s*[|>][+-]?[1-9]?[+-]?\s*$/;
const QUOTED_KEY = /^\s*(?:-\s+)?(["'])(?:(?!\1).)*\1\s*:(?:\s|$)/;
// `{}` vacío (`permissions: {}`) se admite; `${{ ... }}` no empieza por `{`.
const INLINE_MAP = /^\s*(?:-\s+)?(?:[\w.-]+:\s+)?\{(?!\}\s*$)/;
const INLINE_STEPS = /^\s*steps:\s*\S/;

/** Formas que las reglas por líneas no sabrían leer; el texto de un `run: |` no es YAML. */
function shapeFindings(file, lines) {
  const out = [];
  let blockIndent = null;
  lines.forEach((raw, idx) => {
    if (raw.trim() === '') return;
    const indent = /^ */.exec(raw)[0].length;
    if (blockIndent !== null) {
      if (indent > blockIndent) return;
      blockIndent = null;
    }
    if (/^\s*#/.test(raw)) return;
    const line = raw.replace(/\s+#.*$/, '');
    const where = `${file}:${idx + 1}`;
    if (/\bpull_request_target\b/.test(line)) out.push(`${where}: pull_request_target`);
    if (QUOTED_KEY.test(line)) out.push(`${where}: clave entre comillas no revisable`);
    if (INLINE_MAP.test(line) || INLINE_STEPS.test(line)) {
      out.push(`${where}: YAML en línea no revisable, usar bloque`);
    }
    if (BLOCK_SCALAR.test(line)) blockIndent = /^ *(?:- +)?/.exec(line)[0].length;
  });
  return out;
}

const findings = [];

for (const file of workflows) {
  const lines = readFileSync(join(root, file), 'utf8').split(/\r?\n/);
  let hasRootPermissions = false;
  let inJobs = false;
  let currentJob = null;
  let inPermissionsBlock = false; // dentro de un bloque `permissions:` (raíz o de job)
  let permScope = null; // 'raíz' o nombre del job del bloque actual
  let permIndent = 0; // sangría de la clave `permissions:` que abrió el bloque

  findings.push(...shapeFindings(file, lines));

  lines.forEach((raw, idx) => {
    const where = `${file}:${idx + 1}`;
    const line = raw.replace(/\s+#.*$/, '');
    if (/^\s*#/.test(raw) || line.trim() === '') return;

    // Claves de nivel raíz.
    if (/^[^\s]/.test(line)) {
      inJobs = /^jobs:\s*$/.test(line);
      currentJob = null;
      inPermissionsBlock = false;
      permScope = null;
      if (/^permissions:\s*$/.test(line)) {
        hasRootPermissions = true;
        inPermissionsBlock = true;
        permIndent = 0;
        permScope = 'raíz';
      }
      if (/^permissions:\s*write-all\s*$/.test(line)) {
        findings.push(`${where}: permissions: write-all`);
      }
      if (/^permissions:\s*(?!read-all|\s*$)/.test(line)) {
        findings.push(`${where}: permissions abreviado no revisable, usar bloque por clave`);
      }
      return;
    }

    // Nombre de job: sangría 2 bajo `jobs:`.
    if (inJobs) {
      const job = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
      if (job) {
        currentJob = job[1];
        inPermissionsBlock = false;
        return;
      }
    }

    // Bloque permissions (raíz: sangría 2; dentro de job: sangría 4).
    const permHeader = /^( {2}| {4})permissions:\s*(.*)$/.exec(line);
    if (permHeader) {
      inPermissionsBlock = permHeader[2].trim() === '';
      permIndent = permHeader[1].length;
      permScope = currentJob ?? 'raíz';
      if (!inPermissionsBlock && /write-all/.test(permHeader[2])) {
        findings.push(`${where}: permissions: write-all`);
      }
      if (!inPermissionsBlock && /:\s*write\b/.test(permHeader[2])) {
        findings.push(`${where}: permisos de escritura en línea`);
      }
      return;
    }

    if (inPermissionsBlock) {
      // Una clave con la misma sangría o menor que `permissions:` cierra el bloque.
      const indent = /^ */.exec(line)[0].length;
      if (indent <= permIndent) {
        inPermissionsBlock = false;
      }
    }
    if (inPermissionsBlock) {
      const perm = /^ {2,6}([a-z-]+):\s*(\S+)\s*$/.exec(line);
      const prJob = PR_JOB_WRITES.get(file.split('/').at(-1));
      const allowedPrWrite = prJob && permScope === prJob.job && perm && prJob.perms.has(perm[1]);
      if (perm && perm[2] === 'write' && permScope !== RELEASE_JOB && !allowedPrWrite) {
        findings.push(
          `${where}: permiso "${perm[1]}: write" fuera del job ${RELEASE_JOB} (ámbito: ${permScope})`,
        );
      }
    }

    // Actions remotas fijadas por SHA.
    const uses = /^\s*(?:-\s+)?uses:\s*["']?([^"'\s]+)["']?\s*$/.exec(line);
    if (uses) {
      const ref = uses[1];
      if (ref.startsWith('./')) return;
      if (ref.startsWith('docker://')) {
        const digest = ref.split('@')[1] ?? '';
        if (!DIGEST.test(digest))
          findings.push(`${where}: ${ref} no está fijada por digest sha256`);
        return;
      }
      const at = ref.lastIndexOf('@');
      const sha = at === -1 ? '' : ref.slice(at + 1);
      if (!SHA40.test(sha)) {
        findings.push(`${where}: uses: ${ref} no está fijada por SHA de 40 caracteres`);
      }
    }
  });

  if (!hasRootPermissions) {
    findings.push(`${file}: no declara permissions: a nivel raíz`);
  }
}

if (findings.length > 0) {
  console.error('FALLO check-workflows:');
  for (const f of findings) console.error(`  - ${f}`);
  process.exit(1);
}
console.log(
  `OK check-workflows: ${workflows.length} workflow(s) con Actions fijadas por SHA y permisos acotados.`,
);

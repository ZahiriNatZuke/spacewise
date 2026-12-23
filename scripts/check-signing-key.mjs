#!/usr/bin/env node
// The updater private key (TAURI_SIGNING_PRIVATE_KEY) signs the updates every installed copy
// accepts, so it must never share a machine with code of third parties (audit finding H1 and the
// 0.5.3 review). Rules, per job of every workflow:
//  - the key is never in the `env` of the workflow or of a job: only in the `env` of a step;
//  - a job that holds the key is a clean one: it does not check out the repository, does not use
//    a package manager or a build tool (pnpm, npm, npx, node, cargo, tauri build, vite) and uses no
//    action other than downloading and uploading artifacts;
//  - that job checks the SHA-256 of what it downloads (`sha256sum --check`) before it signs.
// And for every job, whether it names the key or not: no `toJSON(secrets)` and no
// `secrets: inherit`, which hand over every secret without writing a name.
// Line-based analysis, in the same simple YAML style check-workflows.mjs understands.
// Use: node scripts/check-signing-key.mjs [rootDir]
// Exit: 0 when it holds, 1 when it does not.

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';

const KEY = /TAURI_SIGNING_PRIVATE_KEY/;
const FORBIDDEN =
  /\bpnpm\b|\bnpm\b|\byarn\b|\bnpx\b|\bnode\s|\btauri\s+build\b|\bvite\b|\bcargo\s+[a-z]|\bgit\s+clone\b|\bgh\s+repo\b|\bpython3?\b|\|\s*(?:ba)?sh\b/;
/** Forms that hand over every secret at once (GitHub expressions ignore case). */
const ALL_SECRETS = /\bsecrets:\s*["']?inherit\b|toJSON\s*\(\s*secrets\s*(?:\)|\.\*)/i;
/** Actions a signing job may use: they only move artifacts between jobs. */
const ALLOWED_ACTIONS = /^actions\/(?:download-artifact|upload-artifact)@/;
const HASH_CHECK = /\bsha256sum\s+(?:--check|-c)\b/;

/** Findings of one workflow text. Exported for the tests. */
export function findingsOf(name, text) {
  const findings = [];
  const jobs = []; // { name, start, lines: [{ n, text, inStep }] }
  let inJobs = false;
  let job = null;
  let inStep = false;
  text.split(/\r?\n/).forEach((raw, idx) => {
    if (/^\s*#/.test(raw) || raw.trim() === '') return;
    const line = raw.replace(/\s+#.*$/, '');
    const indent = /^ */.exec(line)[0].length;
    const n = idx + 1;
    if (ALL_SECRETS.test(line)) {
      findings.push(`${name}:${n}: every secret is handed over at once (${line.trim()})`);
    }
    if (indent === 0) {
      inJobs = /^jobs:\s*$/.test(line);
      job = null;
    } else if (inJobs && indent === 2 && /^ {2}[\w-]+:\s*$/.test(line)) {
      job = { name: line.trim().slice(0, -1), start: n, lines: [] };
      jobs.push(job);
      inStep = false;
      return;
    }
    if (job === null) {
      if (KEY.test(line)) {
        findings.push(
          `${name}:${n}: the updater key is in the env of the workflow: it may only be in the env of a signing step`,
        );
      }
      return;
    }
    if (/^ {6}- /.test(line)) inStep = true;
    else if (indent < 6) inStep = false;
    job.lines.push({ n, text: line, inStep });
  });

  for (const j of jobs) {
    if (!j.lines.some((l) => KEY.test(l.text))) continue;
    for (const l of j.lines) {
      if (KEY.test(l.text) && !l.inStep) {
        findings.push(
          `${name}:${l.n}: the updater key is in the env of the job «${j.name}»: it may only be in the env of a signing step`,
        );
      }
      const uses = /^\s*(?:-\s*)?uses:\s*(\S+)/.exec(l.text);
      if (uses && !ALLOWED_ACTIONS.test(uses[1])) {
        findings.push(
          `${name}:${l.n}: the job «${j.name}» holds the updater key and uses ${uses[1]}: a signing job only downloads and uploads artifacts`,
        );
      }
      // The names of steps and of variables are not commands.
      if (/^\s*-?\s*name:/.test(l.text)) continue;
      if (FORBIDDEN.test(l.text)) {
        findings.push(
          `${name}:${l.n}: the job «${j.name}» holds the updater key and runs code of the project or of third parties (${l.text.trim()})`,
        );
      }
    }
    if (!j.lines.some((l) => HASH_CHECK.test(l.text))) {
      findings.push(
        `${name}:${j.start}: the job «${j.name}» holds the updater key and does not check the SHA-256 of its signer (sha256sum --check)`,
      );
    }
  }
  return findings;
}

function main() {
  const root = resolve(process.argv[2] ?? join(import.meta.dirname, '..'));
  const dir = join(root, '.github', 'workflows');
  const files = existsSync(dir) ? readdirSync(dir).filter((n) => /\.ya?ml$/.test(n)) : [];
  const findings = files.flatMap((name) => findingsOf(name, readFileSync(join(dir, name), 'utf8')));
  if (findings.length > 0) {
    console.error('FALLO check-signing-key:');
    for (const f of findings) console.error(`  - ${f}`);
    return 1;
  }
  console.log(
    `OK check-signing-key: ${files.length} workflow(s), la clave del updater solo esta en un job limpio que firma.`,
  );
  return 0;
}

if (process.argv[1] && import.meta.filename === process.argv[1]) {
  process.exit(main());
}

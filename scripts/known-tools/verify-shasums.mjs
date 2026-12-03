#!/usr/bin/env node
// Verifica la firma GPG separada de `SHASUMS256.txt` de una release de Node (T40, decisión del
// 2026-12-02) con las claves de los publicadores fijadas en `node-release-keys.asc`.
// - Keyring aislado: carpeta temporal nueva para cada llamada (`--homedir`); nunca se usa el
//   keyring del usuario ni el del runner, y no se arranca gpg-agent.
// - `execFile` sin shell y con los argumentos en lista; el contenido descargado nunca se ejecuta.
// - Se exige salida 0 de gpg Y una línea `VALIDSIG` con una clave del keyring fijado.
// Uso: node scripts/known-tools/verify-shasums.mjs <SHASUMS256.txt> <SHASUMS256.txt.sig> [claves.asc]
// Salida: 0 si la firma es válida, 1 si no, 2 si el uso es incorrecto.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

export const DEFAULT_KEYS = join(import.meta.dirname, 'node-release-keys.asc');
const GIT_FOR_WINDOWS_GPG = 'C:/Program Files/Git/usr/bin/gpg.exe';

function findGpg() {
  if (process.env.SPACEWISE_GPG) return process.env.SPACEWISE_GPG;
  if (process.platform === 'win32' && existsSync(GIT_FOR_WINDOWS_GPG)) return GIT_FOR_WINDOWS_GPG;
  return 'gpg';
}

// El gpg de Git for Windows es un programa MSYS: solo entiende rutas POSIX (`/c/Users/...`).
export const posix = (p) =>
  process.platform === 'win32'
    ? p
        .replaceAll(String.fromCharCode(92), '/')
        .replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`)
    : p;

// `agent: true` solo lo usan las pruebas para generar y firmar con claves de prueba.
export function gpg(args, { agent = false } = {}) {
  const flags = agent ? [] : ['--no-autostart'];
  return execFileSync(findGpg(), ['--no-options', '--batch', ...flags, ...args], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: 60_000,
    windowsHide: true,
  });
}

/**
 * @param {Buffer|string} sums contenido de SHASUMS256.txt
 * @param {Buffer} sig firma separada SHASUMS256.txt.sig
 * @returns {string} huella de la clave que firmó
 * @throws si falta gpg, la firma no es válida o la clave no está en el keyring fijado
 */
export function verifyShasumsSignature(
  sums,
  sig,
  { keysFile = DEFAULT_KEYS, what = 'SHASUMS256.txt' } = {},
) {
  const home = mkdtempSync(join(tmpdir(), 'node-sums-gpg-'));
  try {
    const sumsPath = join(home, 'SHASUMS256.txt');
    const sigPath = join(home, 'SHASUMS256.txt.sig');
    writeFileSync(sumsPath, sums);
    writeFileSync(sigPath, sig);
    try {
      gpg(['--homedir', posix(home), '--import', posix(keysFile)]);
    } catch (e) {
      throw new Error(`${what}: no se pudieron importar las claves fijadas (${e.message})`, {
        cause: e,
      });
    }
    let status;
    try {
      status = gpg([
        '--homedir',
        posix(home),
        '--status-fd',
        '1',
        '--verify',
        posix(sigPath),
        posix(sumsPath),
      ]);
    } catch (e) {
      throw new Error(`${what}: la firma GPG no es válida con las claves fijadas`, { cause: e });
    }
    const valid = /^\[GNUPG:\] VALIDSIG \S+ \S+ \S+ \S+ \S+ \S+ \S+ \S+ \S+ ([0-9A-F]{40})$/m.exec(
      status,
    );
    if (!/^\[GNUPG:\] GOODSIG /m.test(status) || !valid) {
      throw new Error(`${what}: la firma GPG no es válida con las claves fijadas`);
    }
    return valid[1];
  } finally {
    rmSync(home, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [sumsPath, sigPath, keys] = process.argv.slice(2);
  if (!sumsPath || !sigPath) {
    console.error('Uso: verify-shasums.mjs <SHASUMS256.txt> <SHASUMS256.txt.sig> [claves.asc]');
    process.exit(2);
  }
  try {
    const fpr = verifyShasumsSignature(readFileSync(sumsPath), readFileSync(sigPath), {
      keysFile: keys ? resolve(keys) : DEFAULT_KEYS,
    });
    console.log(`Firma GPG de SHASUMS256.txt válida (clave primaria ${fpr})`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}

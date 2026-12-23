// Strict validator for the crash report contract (see ../contract.json).
// Every pattern uses plain character classes with bounded repeats: no backtracking risk.

export const MAX_BODY_BYTES = 2048;
export const OMITTED_MESSAGE = 'message omitted';

const FIELDS = [
  'schema',
  'id',
  'version',
  'install',
  'windows',
  'arch',
  'lang',
  'kind',
  'place',
  'message',
];

const ID = /^[0-9a-f]{32}$/;
const VERSION = /^[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}(-[0-9A-Za-z.]{1,20})?$/;
// Only real folders of the project (a test compares the crates with `crates/`): anyone can send a
// report, so the folder name cannot be free text.
const FILE_PLACE =
  /^(crates\/(cleaner|cli|diaglog|helper|rules|scanner|scheduler|testkit)|src-tauri)\/[A-Za-z0-9_./-]+\.rs:[0-9]{1,6}$/;
const DEP_PLACE = /^dep:[A-Za-z0-9_-]{1,64}$/;
const UI_PLACES = ['ui:render', 'ui:error', 'ui:rejection'];
const MESSAGE = /^[\x20-\x7e]{1,300}$/;
const DRIVE_PATH = /[A-Za-z]:[\\/]/;

function validPlace(place) {
  if (typeof place !== 'string') return false;
  if (place === 'unknown' || UI_PLACES.includes(place)) return true;
  if (place.length > 160 || place.includes('..')) return false;
  return FILE_PLACE.test(place) || DEP_PLACE.test(place);
}

function validMessage(message) {
  if (typeof message !== 'string') return false;
  if (message === OMITTED_MESSAGE) return true;
  if (!MESSAGE.test(message)) return false;
  // Defence in depth: this smells like a path, an address or an email.
  if (message.includes('\\') || message.includes('://') || message.includes('@')) return false;
  return !DRIVE_PATH.test(message);
}

/** Returns true only for an object that matches the contract exactly. */
export function validateReport(report) {
  if (report === null || typeof report !== 'object' || Array.isArray(report)) return false;
  const keys = Object.keys(report);
  if (keys.length !== FIELDS.length || !FIELDS.every((k) => keys.includes(k))) return false;
  if (report.schema !== 1) return false;
  if (typeof report.id !== 'string' || !ID.test(report.id)) return false;
  if (typeof report.version !== 'string' || !VERSION.test(report.version)) return false;
  if (!['installed', 'portable'].includes(report.install)) return false;
  if (!Number.isInteger(report.windows) || report.windows < 10000 || report.windows > 99999) {
    return false;
  }
  if (!['x86_64', 'aarch64', 'x86'].includes(report.arch)) return false;
  if (!['es', 'en'].includes(report.lang)) return false;
  if (!['panic', 'startup', 'ui'].includes(report.kind)) return false;
  if (!validPlace(report.place)) return false;
  if ((report.kind === 'ui') !== UI_PLACES.includes(report.place)) return false;
  return validMessage(report.message);
}

/**
 * Reads at most MAX_BODY_BYTES from the request body, counting real bytes.
 * Returns {ok:true, text} or {ok:false, status}.
 */
export async function readBody(request) {
  const declared = request.headers.get('content-length');
  if (declared !== null && Number(declared) > MAX_BODY_BYTES) return { ok: false, status: 413 };
  if (!request.body) return { ok: false, status: 400 };
  const reader = request.body.getReader();
  const chunks = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.byteLength;
    if (total > MAX_BODY_BYTES) {
      await reader.cancel().catch(() => {});
      return { ok: false, status: 413 };
    }
    chunks.push(value);
  }
  const bytes = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  try {
    return { ok: true, text: new TextDecoder('utf-8', { fatal: true }).decode(bytes) };
  } catch {
    return { ok: false, status: 400 };
  }
}

/** Parses and validates a body text. Returns the report or null. */
export function parseReport(text) {
  let value;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  return validateReport(value) ? value : null;
}

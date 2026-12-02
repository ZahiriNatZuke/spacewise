#!/usr/bin/env node
// Scores dependencies with the Socket.dev API before they are added.
// Usage: node scripts/socket-depscore.mjs npm:react cargo:serde npm:vite@7.1.0 ...
// Reads the token from SOCKET_API_TOKEN (never pass it on the command line).
// Without an explicit version, the latest stable version is resolved from the registry.
// Exit code: 0 if every score >= threshold, 1 otherwise, 2 on usage/API errors.

const THRESHOLD = Number(process.env.SOCKET_MIN_SCORE ?? 0.7);
const token = process.env.SOCKET_API_TOKEN;
if (!token) {
  console.error('SOCKET_API_TOKEN is not set');
  process.exit(2);
}

const specs = process.argv.slice(2);
if (specs.length === 0) {
  console.error('usage: socket-depscore.mjs <npm|cargo>:<name>[@version] ...');
  process.exit(2);
}

const UA = { 'user-agent': 'spacewise-depscore' };

async function latest(eco, name) {
  if (eco === 'npm') {
    const r = await fetch(`https://registry.npmjs.org/${name.replace('/', '%2f')}/latest`, { headers: UA });
    if (!r.ok) throw new Error(`npm ${name}: HTTP ${r.status}`);
    return (await r.json()).version;
  }
  const r = await fetch(`https://crates.io/api/v1/crates/${name}`, { headers: UA });
  if (!r.ok) throw new Error(`crates.io ${name}: HTTP ${r.status}`);
  const j = await r.json();
  return j.crate.max_stable_version ?? j.crate.max_version;
}

function parse(spec) {
  const m = /^(npm|cargo):(@?[^@]+)(?:@(.+))?$/.exec(spec);
  if (!m) throw new Error(`bad spec: ${spec}`);
  return { eco: m[1], name: m[2], version: m[3] };
}

const items = [];
for (const spec of specs) {
  const it = parse(spec);
  it.version ??= await latest(it.eco, it.name);
  it.purl = `pkg:${it.eco}/${it.name.startsWith('@') ? it.name.replace('@', '%40') : it.name}@${it.version}`;
  items.push(it);
}

const auth = 'Basic ' + Buffer.from(`${token}:`).toString('base64');
const res = await fetch('https://api.socket.dev/v0/purl?alerts=false&compact=false', {
  method: 'POST',
  headers: { ...UA, authorization: auth, 'content-type': 'application/json' },
  body: JSON.stringify({ components: items.map((i) => ({ purl: i.purl })) }),
});
if (!res.ok) {
  console.error(`Socket API: HTTP ${res.status}`);
  process.exit(2);
}

// The endpoint answers NDJSON, one artifact per line.
// Socket normalizes crate names (_ and - are equivalent on crates.io).
const norm = (k) => k.toLowerCase().replace(/_/g, '-');
const byKey = new Map();
for (const line of (await res.text()).split('\n')) {
  if (!line.trim()) continue;
  let a;
  try { a = JSON.parse(line); } catch { continue; }
  if (!a.name) continue;
  const ns = a.namespace ? `${a.namespace}/` : '';
  byKey.set(norm(`${a.type}:${ns}${a.name}@${a.version}`), a.score);
}

let failed = false;
console.log('package\tversion\toverall\tsupplyChain\tquality\tmaintenance\tvulnerability\tlicense\tverdict');
for (const it of items) {
  const s = byKey.get(norm(`${it.eco}:${it.name}@${it.version}`));
  if (!s) {
    failed = true;
    console.log(`${it.name}\t${it.version}\t-\t-\t-\t-\t-\t-\tNO SCORE`);
    continue;
  }
  const min = Math.min(s.overall ?? 1, s.supplyChain, s.quality, s.maintenance, s.vulnerability, s.license);
  const ok = min >= THRESHOLD;
  if (!ok) failed = true;
  const f = (x) => (x == null ? '-' : x.toFixed(2));
  console.log([it.name, it.version, f(s.overall), f(s.supplyChain), f(s.quality), f(s.maintenance), f(s.vulnerability), f(s.license), ok ? 'OK' : `BELOW ${THRESHOLD}`].join('\t'));
}
process.exitCode = failed ? 1 : 0;

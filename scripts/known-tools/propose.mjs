#!/usr/bin/env node
// Propone altas y bajas para `versions.json` (REQ-075, T41). No descarga paquetes: solo consulta
// los registros (npm, PyPI, releases de GitHub, índice de nodejs.org) y añade las versiones que:
//  - se publicaron hace al menos `minAgeDays` días (campo `time` de npm, fecha de subida de PyPI,
//    `published_at` de la release);
//  - pertenecen a una rama mantenida de la fuente (`branches`) y, dentro de cada rama, a las
//    `max` últimas;
//  - o son el npm que trae un Node de la lista, sea de la rama que sea: van las dos variantes.
// Una versión ya fijada no se cambia. Solo se quita (`expired`) si tiene más de 12 meses y no está
// entre las 3 últimas de su rama. Sin `--write` solo imprime el resultado.
// Uso: node scripts/known-tools/propose.mjs [--write] [--versions <fichero>] [--now <ISO>]
//      [--summary <fichero .md con las altas y bajas>]
//      [--test-origin <origen http de un registro simulado>]
// En CI, `GITHUB_TOKEN` (si existe) solo se envía a api.github.com.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compareVersions, download, downloadJson, fail, shasumOf, unpairedNpm } from './lib.mjs';
import { loadVersions } from './update.mjs';

const HERE = import.meta.dirname;
const DAY_MS = 86_400_000;
const KEEP_MONTHS = 12;
const KEEP_LAST = 3;

function branchOf(version, branches) {
  return branches.find((b) => version.startsWith(`${b}.`));
}

/** Cada lister devuelve candidatos `{version, publishedAt, url, integrity}` de una fuente. */
async function listNpm(source, testOrigin) {
  const origin = testOrigin ?? 'https://registry.npmjs.org';
  const doc = await downloadJson(`${origin}/${source.package.replace('/', '%2F')}`, {
    testOrigin,
    maxBytes: 200 * 1024 * 1024,
  });
  return Object.entries(doc.versions ?? {})
    .filter(([v, meta]) => /^\d+\.\d+\.\d+$/.test(v) && meta.dist?.tarball && meta.dist?.integrity)
    .map(([v, meta]) => ({
      version: v,
      publishedAt: doc.time?.[v],
      url: meta.dist.tarball,
      integrity: meta.dist.integrity,
    }));
}

async function listPypi(source, testOrigin) {
  const origin = testOrigin ?? 'https://pypi.org';
  const doc = await downloadJson(`${origin}/pypi/${source.package}/json`, { testOrigin });
  const out = [];
  for (const [v, files] of Object.entries(doc.releases ?? {})) {
    if (!/^\d+(\.\d+)*$/.test(v)) continue;
    const wheel = files.find(
      (f) =>
        f.packagetype === 'bdist_wheel' && f.filename.endsWith('-py3-none-any.whl') && !f.yanked,
    );
    if (!wheel?.digests?.sha256) continue;
    out.push({
      version: v,
      publishedAt: wheel.upload_time_iso_8601,
      url: wheel.url,
      integrity: `sha256:${wheel.digests.sha256}`,
    });
  }
  return out;
}

async function listGithub(source, testOrigin) {
  const origin = testOrigin ?? 'https://api.github.com';
  const headers = { accept: 'application/vnd.github+json' };
  if (!testOrigin && process.env.GITHUB_TOKEN) {
    headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  }
  const out = [];
  for (let page = 1; page <= 5; page++) {
    const releases = await downloadJson(
      `${origin}/repos/${source.repo}/releases?per_page=50&page=${page}`,
      { testOrigin, headers },
    );
    if (releases.length === 0) break;
    for (const r of releases) {
      const m = /^v?(\d+\.\d+\.\d+)$/.exec(r.tag_name ?? '');
      if (!m || r.draft || r.prerelease) continue;
      const asset = r.assets?.find((a) => a.name === source.asset);
      if (!asset) continue;
      let sha = /^sha256:([0-9a-f]{64})$/.exec(asset.digest ?? '')?.[1];
      if (source.checksumAsset) {
        const sumAsset = r.assets.find((a) => a.name === `${source.asset}${source.checksumAsset}`);
        if (!sumAsset) continue;
        const text = (await download(sumAsset.browser_download_url, { testOrigin })).toString(
          'utf8',
        );
        const published = /^([0-9a-f]{64})\b/.exec(text.trim())?.[1];
        if (!published || (sha && sha !== published)) continue;
        sha = published;
      }
      if (!sha) continue;
      out.push({
        version: m[1],
        publishedAt: r.published_at,
        url: asset.browser_download_url,
        integrity: `sha256:${sha}`,
      });
    }
  }
  return out;
}

/** Zips de Node de win-x64: solo se piden los SHASUMS de las `NODE_LOOKBACK` últimas de cada rama. */
const NODE_LOOKBACK = 4;

async function listNodeZip(source, testOrigin) {
  const origin = testOrigin ?? 'https://nodejs.org';
  const index = await downloadJson(`${origin}/dist/index.json`, { testOrigin });
  const out = [];
  for (const branch of source.branches) {
    const recent = index
      .filter((r) => r.version.startsWith(`v${branch}.`) && r.files?.includes('win-x64-zip'))
      .sort((a, b) => compareVersions(b.version.slice(1), a.version.slice(1)))
      .slice(0, NODE_LOOKBACK);
    for (const r of recent) {
      const zip = `node-${r.version}-win-x64.zip`;
      const base = `${origin}/dist/${r.version}/`;
      const sums = (await download(`${base}SHASUMS256.txt`, { testOrigin })).toString('utf8');
      out.push({
        version: r.version.slice(1),
        publishedAt: r.date,
        npm: r.npm,
        url: `${base}${zip}`,
        integrity: `sha256:${shasumOf(sums, zip, `${source.id} ${r.version}`)}`,
      });
    }
  }
  return out;
}

const LISTERS = { npm: listNpm, pypi: listPypi, github: listGithub, 'node-zip': listNodeZip };

export function select(source, candidates, now, minAgeDays) {
  const limit = now.getTime() - minAgeDays * DAY_MS;
  const eligible = candidates.filter((c) => {
    const t = Date.parse(c.publishedAt ?? '');
    return Number.isFinite(t) && t <= limit && branchOf(c.version, source.branches);
  });
  const picked = [];
  for (const branch of source.branches) {
    eligible
      .filter((c) => branchOf(c.version, [branch]))
      .sort((a, b) => compareVersions(b.version, a.version))
      .slice(0, source.max)
      .forEach((c) => picked.push(c));
  }
  return picked;
}

/** First segments of a version, as many as the branches listed for its source (`0.13` in uv). */
function branchKey(source, version) {
  return version.split('.').slice(0, source.branches[0].split('.').length).join('.');
}

/** The npm version of an entry of either npm variant (registry or Node zip); otherwise undefined. */
function npmVersionOf(source, entry) {
  if (source.tool === 'npm') return entry.version;
  return source.tool === 'npm-node' ? entry.npm : undefined;
}

/**
 * Entries to retire: published over KEEP_MONTHS ago and not among the last KEEP_LAST (or `max`, if
 * greater, so `select` does not bring them back) of their branch.
 *
 * The verifier compares an npm with both variants of its version. With only one left, the official
 * npm of the other would show as untrusted, so a version leaves both variants or none.
 */
export function expired(sources, entries, now) {
  const cutoff = new Date(
    Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - KEEP_MONTHS, now.getUTCDate()),
  )
    .toISOString()
    .slice(0, 10);
  const byId = new Map(sources.map((s) => [s.id, s]));
  const groups = new Map();
  for (const e of entries) {
    const key = `${e.source} ${branchKey(byId.get(e.source), e.version)}`;
    groups.set(key, [...(groups.get(key) ?? []), e]);
  }
  const old = new Set();
  for (const group of groups.values()) {
    const keep = Math.max(KEEP_LAST, byId.get(group[0].source).max);
    group
      .sort((a, b) => compareVersions(b.version, a.version))
      .slice(keep)
      .filter((e) => e.published < cutoff)
      .forEach((e) => old.add(e));
  }
  const npmKept = new Set(
    entries.filter((e) => !old.has(e)).map((e) => npmVersionOf(byId.get(e.source), e)),
  );
  return entries.filter((e) => {
    const npm = npmVersionOf(byId.get(e.source), e);
    return old.has(e) && !(npm !== undefined && npmKept.has(npm));
  });
}

export async function propose({ versionsPath, now, testOrigin }) {
  loadVersions(versionsPath);
  const data = JSON.parse(readFileSync(versionsPath, 'utf8'));
  const today = now.toISOString().slice(0, 10);
  const future = data.entries.find((e) => e.published > today);
  if (future) fail(`${future.source} ${future.version}: \`published\` está en el futuro`);
  const known = new Set(data.entries.map((e) => `${e.source}@${e.version}`));
  let fresh = [];
  const add = (source, c) => {
    const published = new Date(c.publishedAt).toISOString().slice(0, 10);
    const entry = { source: source.id, version: c.version, published };
    if (source.kind === 'node-zip') entry.npm = c.npm;
    fresh.push({ ...entry, url: c.url, integrity: c.integrity });
  };
  const listed = new Map();
  for (const source of data.sources) {
    const lister = LISTERS[source.kind];
    if (!lister) fail(`tipo de fuente desconocido: ${source.kind}`);
    const candidates = await lister(source, testOrigin);
    listed.set(source.tool, { source, candidates });
    for (const c of select(source, candidates, now, data.minAgeDays)) {
      if (!known.has(`${source.id}@${c.version}`)) add(source, c);
    }
  }
  for (const version of unpairedNpm(data.sources, [...data.entries, ...fresh])) {
    const { source, candidates } = listed.get('npm');
    const c = candidates.find((x) => x.version === version);
    const published = Date.parse(c?.publishedAt ?? '');
    if (published <= now.getTime() - data.minAgeDays * DAY_MS) {
      add(source, c);
      continue;
    }
    // A pinned Node cannot stay without its pair; a new one waits, and the other tools go on.
    const why = `npm ${version} viene con un Node de la lista y no está en el registro desde hace ${data.minAgeDays} días`;
    if (data.entries.some((e) => e.npm === version)) fail(why);
    console.error(`AVISO: ${why}; ese Node no entra todavía`);
    fresh = fresh.filter((e) => e.npm !== version);
  }
  // The rule runs on the final list: what it would retire does not enter, and it is stable.
  const all = [...data.entries, ...fresh];
  const out = new Set(expired(data.sources, all, now));
  const added = fresh.filter((e) => !out.has(e));
  const removed = data.entries.filter((e) => out.has(e));
  data.entries = all.filter((e) => !out.has(e));
  const order = new Map(data.sources.map((s, i) => [s.id, i]));
  data.entries.sort(
    (a, b) => order.get(a.source) - order.get(b.source) || compareVersions(a.version, b.version),
  );
  return { data, added, removed };
}

async function main() {
  const argv = process.argv.slice(2);
  let write = false;
  let versionsPath = join(HERE, 'versions.json');
  let now = new Date();
  let testOrigin;
  let summary;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--write') write = true;
    else if (argv[i] === '--versions') versionsPath = resolve(argv[++i] ?? '');
    else if (argv[i] === '--now') now = new Date(argv[++i]);
    else if (argv[i] === '--test-origin') testOrigin = argv[++i];
    else if (argv[i] === '--summary') summary = resolve(argv[++i] ?? '');
    else {
      console.error(
        'Uso: node propose.mjs [--write] [--versions fichero] [--now ISO] [--summary fichero] [--test-origin origen]',
      );
      process.exit(2);
    }
  }
  if (Number.isNaN(now.getTime())) fail('--now no es una fecha válida');
  const { data, added, removed } = await propose({ versionsPath, now, testOrigin });
  const line = (e) => `${e.source} ${e.version} (publicada el ${e.published})`;
  for (const a of added) console.log(`+ ${line(a)}`);
  for (const r of removed) console.log(`- ${line(r)}`);
  console.log(`${added.length} versiones nuevas propuestas, ${removed.length} retiradas`);
  if (summary) {
    const list = (title, es) =>
      `${title}: ${es.length}\n${es.map((e) => `- ${line(e)}\n`).join('')}`;
    writeFileSync(summary, `${list('Entran', added)}\n${list('Salen', removed)}`);
  }
  if (write && added.length + removed.length > 0) {
    const tmp = `${versionsPath}.tmp`;
    writeFileSync(tmp, `${JSON.stringify(data, null, 2)}\n`);
    renameSync(tmp, versionsPath);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((err) => {
    console.error(`FALLO propose.mjs: ${err.message}`);
    process.exit(1);
  });
}

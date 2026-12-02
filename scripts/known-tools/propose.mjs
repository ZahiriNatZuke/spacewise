#!/usr/bin/env node
// Propone versiones nuevas para `versions.json` (REQ-075, T41). No descarga paquetes: solo consulta
// los registros (npm, PyPI, releases de GitHub, índice de nodejs.org) y añade las versiones que:
//  - se publicaron hace al menos `minAgeDays` días (campo `time` de npm, fecha de subida de PyPI,
//    `published_at` de la release);
//  - pertenecen a una rama mantenida de la fuente (`branches`) y, dentro de cada rama, a las
//    `max` últimas.
// Una versión ya fijada nunca se quita ni se cambia. Sin `--write` solo imprime el resultado.
// Uso: node scripts/known-tools/propose.mjs [--write] [--versions <fichero>] [--now <ISO>]
//      [--test-origin <origen http de un registro simulado>]
// En CI, `GITHUB_TOKEN` (si existe) solo se envía a api.github.com.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compareVersions, download, downloadJson, fail, shasumOf } from './lib.mjs';

const HERE = import.meta.dirname;
const DAY_MS = 86_400_000;

/** JSON con sangría de 2 y arrays de cadenas en una línea: ya sale con el formato de prettier. */
export function formatVersions(data) {
  const json = JSON.stringify(data, null, 2);
  const inline = json.replace(/\[\s+((?:"[^"\n]*",?\s*)+)\]/g, (_, items) => {
    return `[${items.trim().replace(/,\s+/g, ', ')}]`;
  });
  return `${inline}\n`;
}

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

export async function propose({ versionsPath, now, testOrigin }) {
  const data = JSON.parse(readFileSync(versionsPath, 'utf8'));
  const known = new Set(data.entries.map((e) => `${e.source}@${e.version}`));
  const added = [];
  for (const source of data.sources) {
    const lister = LISTERS[source.kind];
    if (!lister) fail(`tipo de fuente desconocido: ${source.kind}`);
    const candidates = await lister(source, testOrigin);
    for (const c of select(source, candidates, now, data.minAgeDays)) {
      if (known.has(`${source.id}@${c.version}`)) continue;
      const entry = { source: source.id, version: c.version, url: c.url, integrity: c.integrity };
      data.entries.push(entry);
      added.push({ ...entry, publishedAt: c.publishedAt });
    }
  }
  const order = new Map(data.sources.map((s, i) => [s.id, i]));
  data.entries.sort(
    (a, b) => order.get(a.source) - order.get(b.source) || compareVersions(a.version, b.version),
  );
  return { data, added };
}

async function main() {
  const argv = process.argv.slice(2);
  let write = false;
  let versionsPath = join(HERE, 'versions.json');
  let now = new Date();
  let testOrigin;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--write') write = true;
    else if (argv[i] === '--versions') versionsPath = resolve(argv[++i] ?? '');
    else if (argv[i] === '--now') now = new Date(argv[++i]);
    else if (argv[i] === '--test-origin') testOrigin = argv[++i];
    else {
      console.error(
        'Uso: node propose.mjs [--write] [--versions fichero] [--now ISO] [--test-origin origen]',
      );
      process.exit(2);
    }
  }
  if (Number.isNaN(now.getTime())) fail('--now no es una fecha válida');
  const { data, added } = await propose({ versionsPath, now, testOrigin });
  for (const a of added) console.log(`+ ${a.source} ${a.version} (publicada ${a.publishedAt})`);
  console.log(`${added.length} versiones nuevas propuestas`);
  if (write && added.length > 0) {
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

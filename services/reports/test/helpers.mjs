import { readFileSync } from 'node:fs';
import { ReportLedger } from '../src/ledger.mjs';

export const contract = JSON.parse(
  readFileSync(new URL('../contract.json', import.meta.url), 'utf8'),
);
export const base = contract.valid[0].report;
export const report = (over = {}) => ({ ...base, ...over });

export function fakeStorage() {
  const map = new Map();
  return {
    map,
    alarm: null,
    async get(k) {
      return map.has(k) ? structuredClone(map.get(k)) : undefined;
    },
    async put(k, v) {
      map.set(k, structuredClone(v));
    },
    async delete(k) {
      return map.delete(k);
    },
    async list({ prefix }) {
      return new Map([...map].filter(([k]) => k.startsWith(prefix)));
    },
    async setAlarm(t) {
      this.alarm = t;
    },
  };
}

// In-memory GitHub. `script` can make calls fail or lose their answer.
export function fakeGithub() {
  const gh = {
    issues: [],
    calls: [],
    failPost: 0, // next N POSTs answer 500 without creating
    losePost: 0, // next N POSTs create but the answer never arrives
    failAll: false,
    async fetch(url, init) {
      gh.calls.push({ url, init });
      const u = new URL(url);
      const json = (status, data) =>
        new Response(JSON.stringify(data), {
          status,
          headers: { 'content-type': 'application/json' },
        });
      if (gh.failAll) return json(500, {});
      if (init.method === 'POST') {
        if (gh.failPost > 0) {
          gh.failPost -= 1;
          return json(500, {});
        }
        const b = JSON.parse(init.body);
        const issue = { number: gh.issues.length + 1, state: 'open', ...b };
        gh.issues.push(issue);
        if (gh.losePost > 0) {
          gh.losePost -= 1;
          throw new Error('connection lost');
        }
        return json(201, { number: issue.number });
      }
      if (init.method === 'PATCH') {
        const issue = gh.issues.find((i) => i.number === Number(u.pathname.split('/').pop()));
        if (!issue || issue.deleted) return json(404, {});
        issue.body = JSON.parse(init.body).body;
        return json(200, { number: issue.number });
      }
      const page = Number(u.searchParams.get('page'));
      const all = gh.issues.filter((i) => !i.deleted);
      return json(200, all.slice((page - 1) * 100, page * 100));
    },
  };
  return gh;
}

export function setup(over = {}) {
  const storage = fakeStorage();
  const gh = fakeGithub();
  const clock = { t: Date.UTC(2026, 11, 17, 12, 0, 0) };
  const ledger = new ReportLedger(
    { storage },
    { GITHUB_TOKEN: 'test-token', GITHUB_REPO: 'owner/repo', ...over },
    { fetch: gh.fetch, now: () => clock.t },
  );
  return { storage, gh, clock, ledger };
}

export async function submit(ledger, r) {
  const res = await ledger.fetch(
    new Request('https://ledger.internal/submit', { method: 'POST', body: JSON.stringify(r) }),
  );
  return { code: res.status, ...(await res.json()) };
}

export function makeEnv(ledger, over = {}) {
  const limiter = {
    keys: [],
    allow: true,
    async limit({ key }) {
      this.keys.push(key);
      return { success: this.allow };
    },
  };
  const env = {
    ENABLED: 'true',
    ORIGIN_LIMIT: limiter,
    REPORT_LEDGER: {
      idFromName: (n) => n,
      get: () => ({ fetch: (req) => ledger.fetch(req) }),
    },
    ...over,
  };
  return env;
}

export const post = (body, headers = {}) =>
  new Request('https://x.test/v1/reports', {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...headers },
    body: typeof body === 'string' ? body : JSON.stringify(body),
  });

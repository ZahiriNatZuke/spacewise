// Durable Object `ReportLedger`: one instance with a fixed name. Uses only the KV API of
// ctx.storage (get/put/delete/list/setAlarm). It never receives the sender's address.
//
// Concurrency: every submission goes through one promise queue per instance. The daily quota,
// the signature reservation and the GitHub call are one critical section: while a GitHub call
// is awaited, other events could otherwise interleave (fetch opens the input gate) and two equal
// reports would both create an issue. The volume is tiny (a few reports per day), so a single
// queue costs nothing and is simpler to reason about than one per signature.

import { signatureOf } from './signature.mjs';
import { bodyFor, titleFor } from './issue.mjs';
import { GithubError, makeGithub } from './github.mjs';
import { publicMessage } from './messages.mjs';
import { parseReport } from './validate.mjs';

const DAY_MS = 86_400_000;
const SEEN_TTL_MS = 90 * DAY_MS;
const MAX_VERSIONS = 20;
const DEFAULT_DAILY_LIMIT = 50;
const DEFAULT_HOURLY_LIMIT = 10;
const ACCEPTED_CAP = 500;

const json = (status, label) =>
  new Response(JSON.stringify({ status: label }), {
    status,
    headers: { 'content-type': 'application/json' },
  });

export class ReportLedger {
  // `deps` is only used by tests; Cloudflare passes (ctx, env).
  constructor(ctx, env, deps = {}) {
    this.storage = ctx.storage;
    this.env = env;
    this.now = deps.now ?? (() => Date.now());
    this.fetchImpl = deps.fetch ?? ((...args) => globalThis.fetch(...args));
    this.queue = Promise.resolve();
  }

  async fetch(request) {
    const received = parseReport(await request.text());
    if (!received) return json(400, 'rejected');
    // Anyone can call the service, so free text never reaches the public repository.
    const report = { ...received, message: publicMessage(received.message) };
    const run = this.queue.then(() => this.submit(report));
    this.queue = run.catch(() => {});
    try {
      return await run;
    } catch {
      return json(503, 'unavailable');
    }
  }

  async submit(report) {
    const now = this.now();
    const iso = new Date(now).toISOString();
    const day = iso.slice(0, 10);
    const hour = iso.slice(11, 13);
    const dailyLimit = Number(this.env.DAILY_LIMIT) || DEFAULT_DAILY_LIMIT;
    const hourlyLimit = Number(this.env.HOURLY_LIMIT) || DEFAULT_HOURLY_LIMIT;

    if (await this.storage.get(`seen:${report.id}`)) return json(202, 'accepted');

    const quota = {
      accepted: 0,
      created: 0,
      hour,
      inHour: 0,
      ...(await this.storage.get(`day:${day}`)),
    };
    if (quota.hour !== hour) Object.assign(quota, { hour, inHour: 0 });
    // Attempts count before GitHub is called: while it fails, nobody can keep the queue busy or
    // fill the storage.
    const spend = () => this.storage.put(`day:${day}`, quota);
    if (quota.accepted >= ACCEPTED_CAP) return json(429, 'limited');

    const signature = await signatureOf(report);
    const key = `sig:${signature}`;
    const github = makeGithub({
      fetch: this.fetchImpl,
      token: this.env.GITHUB_TOKEN,
      repo: this.env.GITHUB_REPO,
    });

    let record = await this.storage.get(key);
    let spent = false;

    if (record?.issue) {
      quota.accepted += 1;
      spent = true;
      await spend();
      const next = this.bump(record, report);
      const result = await github.updateBody(
        record.issue,
        bodyFor(report, signature, next.count, next.versions),
      );
      if (result === 'ok') {
        record = next;
      } else {
        // The issue is gone: start over with a new one.
        record = { issue: null, count: record.count, versions: record.versions, pending: true };
      }
    }

    if (!record?.issue) {
      if (quota.created >= dailyLimit || quota.inHour >= hourlyLimit) return json(429, 'limited');
      if (!spent) quota.accepted += 1;
      quota.created += 1;
      quota.inHour += 1;
      await spend();
      const hadReservation = Boolean(record?.pending);
      // Reserve the signature before talking to GitHub; the reservation survives a failure.
      record ??= { issue: null, count: 0, versions: [], pending: true };
      record.pending = true;
      await this.storage.put(key, record);

      // A previous attempt may have created the issue without us seeing the answer.
      const existing = hadReservation ? await github.findByMarker(signature) : null;
      const next = this.bump(record, report);
      const body = bodyFor(report, signature, next.count, next.versions);
      if (existing !== null) {
        const result = await github.updateBody(existing, body);
        if (result === 'ok') {
          record = { ...next, issue: existing };
        } else {
          record = { ...next, issue: await github.createIssue(titleFor(report, signature), body) };
        }
      } else {
        record = { ...next, issue: await github.createIssue(titleFor(report, signature), body) };
      }
    }

    record.pending = false;
    await this.storage.put(key, record);
    await this.storage.put(`seen:${report.id}`, now);
    await this.scheduleCleanup(now);
    return json(202, 'accepted');
  }

  bump(record, report) {
    const versions = record.versions.includes(report.version)
      ? record.versions
      : [...record.versions, report.version].slice(-MAX_VERSIONS);
    return { issue: record.issue, count: record.count + 1, versions, pending: false };
  }

  async scheduleCleanup(now) {
    const next = await this.storage.get('meta:alarm');
    if (typeof next === 'number' && next > now) return;
    await this.storage.put('meta:alarm', now + DAY_MS);
    await this.storage.setAlarm(now + DAY_MS);
  }

  // Drops ids seen more than 90 days ago and quotas of past days. Signatures stay.
  async alarm() {
    const now = this.now();
    const today = new Date(now).toISOString().slice(0, 10);
    for (const [key, seenAt] of await this.storage.list({ prefix: 'seen:' })) {
      if (now - seenAt > SEEN_TTL_MS) await this.storage.delete(key);
    }
    for (const key of (await this.storage.list({ prefix: 'day:' })).keys()) {
      if (key.slice(4) < today) await this.storage.delete(key);
    }
    await this.storage.delete('meta:alarm');
  }
}

export { GithubError };

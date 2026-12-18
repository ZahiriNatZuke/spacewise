// Cloudflare Worker: receives crash reports and hands them to the ReportLedger Durable Object.
// Nothing in here logs, and the sender's address only reaches the rate limiter binding.

import { originKey } from './origin.mjs';
import { parseReport, readBody } from './validate.mjs';

export { ReportLedger } from './ledger.mjs';

const respond = (status, label) =>
  new Response(JSON.stringify({ status: label }), {
    status,
    headers: { 'content-type': 'application/json', 'cache-control': 'no-store' },
  });

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname !== '/v1/reports') return respond(404, 'not_found');
    if (request.method !== 'POST') return respond(405, 'method_not_allowed');
    // Kill switch first: a disabled service neither reads the body nor calls anyone.
    if (env.ENABLED !== 'true') return respond(410, 'disabled');

    const type = request.headers.get('content-type') ?? '';
    if (!/^application\/json\s*(;|$)/i.test(type)) return respond(415, 'rejected');

    const origin = request.headers.get('cf-connecting-ip') ?? 'no-origin';
    const verdict = await env.ORIGIN_LIMIT.limit({ key: originKey(origin) });
    if (!verdict.success) return respond(429, 'limited');

    const body = await readBody(request);
    if (!body.ok) return respond(body.status, 'rejected');
    const report = parseReport(body.text);
    if (!report) return respond(400, 'rejected');

    try {
      const ns = env.REPORT_LEDGER;
      const ledger = ns.get(ns.idFromName('ledger'));
      const answer = await ledger.fetch(
        new Request('https://ledger.internal/submit', { method: 'POST', body: body.text }),
      );
      const { status } = await answer.json();
      if (answer.status === 202 && status === 'accepted') return respond(202, 'accepted');
      if (answer.status === 429) return respond(429, 'limited');
      if (answer.status === 400) return respond(400, 'rejected');
      return respond(503, 'unavailable');
    } catch {
      return respond(503, 'unavailable');
    }
  },
};

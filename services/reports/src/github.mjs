// Minimal GitHub client. `fetch` is injectable; every call has a 10 s timeout and never follows redirects.

import { LABELS, markerFor } from './issue.mjs';

const TIMEOUT_MS = 10_000;
const MAX_PAGES = 3;

export class GithubError extends Error {}

export function makeGithub({ fetch, token, repo }) {
  async function call(method, path, body) {
    let response;
    try {
      response = await fetch(`https://api.github.com/repos/${repo}${path}`, {
        method,
        redirect: 'manual',
        signal: AbortSignal.timeout(TIMEOUT_MS),
        headers: {
          Accept: 'application/vnd.github+json',
          'X-GitHub-Api-Version': '2022-11-28',
          'User-Agent': 'spacewise-reports',
          Authorization: `Bearer ${token}`,
          ...(body ? { 'Content-Type': 'application/json' } : {}),
        },
        body: body ? JSON.stringify(body) : undefined,
      });
    } catch {
      throw new GithubError('network');
    }
    let data = null;
    try {
      data = await response.json();
    } catch {
      /* no body */
    }
    return { status: response.status, ok: response.status >= 200 && response.status < 300, data };
  }

  return {
    /** Creates an issue and returns its number. */
    async createIssue(title, body) {
      const r = await call('POST', '/issues', { title, body, labels: LABELS });
      if (!r.ok || !Number.isInteger(r.data?.number)) throw new GithubError('create');
      return r.data.number;
    },
    /** Rewrites the body of an issue. Returns 'ok' or 'gone' (404/410); throws otherwise. */
    async updateBody(number, body) {
      const r = await call('PATCH', `/issues/${number}`, { body });
      if (r.ok) return 'ok';
      if (r.status === 404 || r.status === 410) return 'gone';
      throw new GithubError('update');
    },
    /** Looks for the hidden marker among labelled issues (list endpoint: search lags behind). */
    async findByMarker(signature) {
      const marker = markerFor(signature);
      for (let page = 1; page <= MAX_PAGES; page += 1) {
        const r = await call(
          'GET',
          `/issues?labels=crash-report&state=all&per_page=100&page=${page}`,
        );
        if (!r.ok || !Array.isArray(r.data)) throw new GithubError('list');
        const hit = r.data.find(
          (i) => !i.pull_request && typeof i.body === 'string' && i.body.startsWith(marker),
        );
        if (hit) return hit.number;
        if (r.data.length < 100) break;
      }
      return null;
    },
  };
}

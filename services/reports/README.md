# spacewise-reports

A Cloudflare Worker that turns crash reports from the app into issues of the public repository.
The app only sends a report after the person agreed (see the app's privacy page).

## What it does

- `POST /v1/reports` with `application/json`, at most 2048 bytes, exactly the schema in `contract.json`.
- Creates one GitHub issue per signature (kind, place and message with numbers normalised) and
  raises a counter and the list of versions in the same issue when it repeats. It never reopens a closed issue.
- The same report id sent twice counts once. Limits: 10 requests per minute per origin, 50 new
  issues (10 per hour) and 500 reports per UTC day. Attempts count even when GitHub fails. An IPv6
  origin is its /64.
- The issue title is generic: the kind and 8 digits of the signature. The place goes only inside the
  code block, and a file place must be in a real folder of the project (a new crate has to be added in
  `src/validate.mjs`; a test compares the list with `crates/`).
- Only the known messages of the Rust runtime are published; any other text becomes
  `message omitted`, because the service cannot tell the app from anyone else.
- Answers: 202 accepted, 400/413/415 rejected (final), 404, 405, 410 disabled, 429 limited,
  503 unavailable (retry later).

## What it stores, and what it does not

Stored in the Durable Object: report ids seen (dropped after 90 days), per-day counters (dropped
the next day), and per signature the issue number, a counter and up to 20 versions.
Not stored or logged: IP addresses (the rate limiter binding keeps no address and the Durable
Object never receives it), the request body, tokens. `observability` is off.

## Test

    pnpm test:reports

GitHub and storage are simulated; no network, no real waiting.

## Deploy

Needs a Cloudflare account and a fine-grained GitHub token limited to this repository with
only "Issues: read and write".

    cd services/reports
    pnpm exec wrangler secret put GITHUB_TOKEN
    pnpm exec wrangler deploy

`wrangler` is not a dependency of the project: run it on demand. The account id is not in the repo.

The service answers only at `https://spacewise-reports.kernelshift.tech` (`routes` in `wrangler.jsonc`), and the repository
variable `SPACEWISE_REPORTS_URL` holds that address. Never use the `workers.dev` one: it carries the name of the account
and ends up inside the published app. `release.yml` refuses it.

## Switch off

Set `ENABLED` to anything but `"true"` and deploy. The service answers 410 before reading the
body, and the app deletes the pending report without retrying.

## Rotate the token

Create the new token in GitHub, run `wrangler secret put GITHUB_TOKEN`, then revoke the old one.
While the token is invalid the service answers 503 and the app retries later.

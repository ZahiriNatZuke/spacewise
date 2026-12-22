# Verification: Compact known-tools table and one-year retention

## Environment

- Revision: branch `feat/known-tools-compact-table`, over `57d995b`
- Relevant runtime and tool versions: Windows 11, project toolchain, 2026-12-22

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | generated code compared with the reference saved before the change | pass | `cmp` equal; SHA-256 `3244fb3d…c057` (`known_tools.rs`) and `b3393220…2dee` (hashes) |
| REQ-002 | size of the regenerated table | pass | 2,223,871 → 1,097,246 bytes; cap unchanged at 4 MiB |
| REQ-003 | 24 broken tables | pass | `verify::known::broken_tables_are_rejected_by_the_build` |
| REQ-004 | tests and official regeneration | pass | `update.test.mjs`; `update.mjs --check` identical, from the official origins |
| REQ-005 | tests and simulation on the real registries | pass | limit day, 29 February, last 3, `max`, 0.13/0.14; `propose.mjs --now 2027-12-22T00:00:00Z` on 2026-12-22 adds 6 (pnpm 12.30.0 and 12.30.1, uv 0.13.16 and 0.13.17, pnpm-standalone 12.30.1, Node 26.15.1) and retires 11 (pnpm 12 ×4, pip ×1, uv ×5, pnpm-standalone ×1) |
| REQ-006 | test with two runs and versions gone from the registry | pass | `update.test.mjs` |
| REQ-007 | dates read from npm, PyPI, GitHub and nodejs.org by a one-off script; list compared with `main` | pass | 41 of 41 dated; the list equals `main` except `published` and `npm`; today the rule retires none |
| REQ-008 | test in both directions and leaving together | pass | `update.test.mjs` |
| REQ-009 | test of unreal days, missing or wrong npm, future date | pass | `update.test.mjs` |
| REQ-010 | workflow check and review | pass | `check-workflows.mjs` ok; the new job has not run yet on GitHub (needs the branch pushed) |

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| test | `cargo test --workspace`; `node --test scripts/known-tools/update.test.mjs` | pass | vitest and reports left to CI: no file of the interface changes |
| lint | clippy workspace; eslint on `scripts/known-tools` | pass | no warnings |
| format | `cargo fmt --check`, `prettier --check .` | pass | |
| supply-chain | `check:scripts`, `cargo deny check` | pass | no dependency added |
| build | no | skip | embedded code identical and no TypeScript changed; CI runs it |
| typecheck | no | skip | embedded code identical and no TypeScript changed; CI runs it |
| e2e | no | skip | embedded code identical and no TypeScript changed; CI runs it |
| package | no | skip | runs in the release workflow |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint and formatting pass; type checking and build are left to CI.
- [ ] Secret scanning passes (gitleaks runs in CI).
- [x] No unrelated changes are present.

## Deviations and residual risk

- The `known-tools-table` job and the weekly PR text have only been checked by reading; they run on GitHub.
- A duplicated JSON key is not seen by the reader; the byte-for-byte regeneration rules it out.
- Before this change and still so: an npm version known in only one variant (10.9.9, 11.19.1 and 11.20.0 only from the Node
  zip) shows as "untrusted" when installed from the registry.

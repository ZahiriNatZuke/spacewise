# Plan: Compact known-tools table and one-year retention

## Design

Schema 2: `{schema, hashes[], paths[], files[[path, hash]], tools{tool{version{source, integrity, files[file index]}}}}`.
`paths` and `files` are sorted, so the same content gives the same bytes. `generate` resolves the indexes and writes the same
Rust source as before; `EmbeddedEntry` and the verifier do not change. Schema 1 is no longer accepted: the table and its
reader live in the same repository and are built together, so no migration is needed.

Layout: one hash or path per line; `files` and each version on one line. A duplicated JSON key is not detected by the reader (as
before); the byte-for-byte regeneration in CI and release is what rules it out.

`versions.json` entries gain `published` (UTC day). Node entries also pin `npm`, the version inside the
zip, checked against its `package.json`. A branch is the first segments of the version, as many as the listed branches have.
New candidates are added first and the rule runs on the final list, so nothing enters and leaves in the same run. For Node, the
last 3 count Node versions, not npm versions. Twelve months are counted by calendar from the date of the run.

## Tasks

- [x] T1 — Keep the current generated code as the reference to compare with (REQ-001)
- [x] T2 — Write schema 2 in `lib.mjs`, with tests (REQ-002, REQ-004)
- [x] T3 — Read and validate schema 2 in `build_support`, with broken tables (REQ-001, REQ-003)
- [x] T4 — Regenerate the table from the official origins and compare the generated code (REQ-001, REQ-002)
- [x] T5 — Retention in `propose.mjs`, with tests, and text of the weekly PR (REQ-005, REQ-006, REQ-008, REQ-009)
- [x] T6 — Pin the publication dates of today's versions (REQ-007)
- [x] T8 — Table check in the CI launched by hand, and list of changes in the weekly PR (REQ-010)
- [x] T7 — Threat model es/en and changelog (REQ-005)

## Verification

- Node tests of the generator, `cargo test` and clippy, format, workflow and path checks, `update.mjs --check`.
- Comparison of `OUT_DIR` before and after (REQ-001).

## Rollback

Revert the commit and, if weekly updates came after it, regenerate with the former `update.mjs` and pass `--check`. Nothing is stored on the user's PC.

## Plan review

- 2026-12-22, independent reviewer: `revise`, 1 blocking, 6 important, 4 minor. All accepted: REQ-008 (blocking), branches by
  segments, stable runs, CI check, reader cases, date validation, layout, rollback, `pick-node-zip.mjs` kept working, Node counting,
  reference kept outside `target`.

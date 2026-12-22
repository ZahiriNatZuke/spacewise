# Specification: Compact known-tools table and one-year retention

## Summary

The table stores each path and each `(path, hash)` pair once. The weekly job also retires versions over 12 months old,
always keeping the last 3 of each branch.

## Requirements

- **REQ-001** — For the versions pinned today, the code and hashes that `build.rs` generates from the new table are byte
  for byte those generated from the old one.
  - Request: «Cambiar el formato de la tabla de herramientas conocidas para no repetir las listas de ficheros»
  - Verify: cmd compare `known_tools.rs` and `known_tools_hashes.bin` generated before and after
- **REQ-002** — The table for those same versions takes less than half its former 2,223,871 bytes, and `MAX_TABLE_BYTES` stays
  at 4 MiB.
  - Request: «el tope se queda en 4 MiB»
  - Verify: cmd size of `known-tools.json`
- **REQ-003** — The build rejects a table with another schema, an invalid or repeated path, a repeated pair, an index that
  is out of range, negative or not an integer, an empty list, or a version whose resolved paths repeat (ignoring case, also when
  they come from different indexes).
  - Request: derived: the table decides which tool is trusted, and the new indexes are new ways to break it
  - Verify: test `verify::known` broken tables
- **REQ-004** — The generator is deterministic and stores each path, pair and hash once.
  - Request: derived: CI compares the table byte for byte
  - Verify: test `scripts/known-tools/update.test.mjs` and `update.mjs --check`
- **REQ-005** — The weekly proposal removes a pinned version only if it was published over 12 months ago and it is not among
  the last 3 of its branch (or the last `max`, if greater). A branch has as many segments as the listed branches of its source, so 0.13 and
  0.14 stay apart when neither is listed. Exactly 12 months old is kept.
  - Request: «quitar solo las versiones con más de 12 meses dejando siempre al menos las 3 últimas de cada rama»
  - Verify: test `scripts/known-tools/update.test.mjs`
- **REQ-006** — Two runs in a row on the same registry and date give the same list, even when a pinned version is gone from the
  registry; a week with only removals also updates the list.
  - Request: derived: otherwise the list would flip every week or never shrink
  - Verify: test `scripts/known-tools/update.test.mjs`
- **REQ-007** — All 41 versions pinned today carry the publication date given by its official registry, and no version is
  removed by this change.
  - Request: derived: the rule needs the date
  - Verify: cmd compare `versions.json` with the registries and with `main`

- **REQ-008** — An `npm` version is never removed from one variant (registry or Node zip) while the other keeps it.
  - Request: derived: with one variant left, the official npm of the other would show as "untrusted" (`package.rs`, `compare_variants`)
  - Verify: test `scripts/known-tools/update.test.mjs`, both directions
- **REQ-009** — A pinned entry without a real `published` day, or a Node entry without the npm version it carries, stops the
  generator; a future date stops the proposal.
  - Request: derived: a wrong date would keep a version forever, or remove it early, without notice
  - Verify: test `scripts/known-tools/update.test.mjs`
- **REQ-010** — The CI launched by hand on the weekly PR regenerates the table and compares it, and the PR lists what enters and
  leaves.
  - Request: derived: the diff of a table made of indexes cannot be reviewed by eye
  - Verify: cmd `node scripts/check-workflows.mjs`; review of both workflows

## Acceptance

- Project commands of `.sdd/project.json` that touch the change pass, and a security review has no blocking finding.

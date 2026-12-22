# Research: Compact known-tools table and one-year retention

## Current behavior

- `update.mjs` downloads what `versions.json` pins, checks integrity and writes schema 1: `hashes[]` interned, and for
  each version its full `[path, hash index]` list (`scripts/known-tools/lib.mjs`, `buildTable` / `serializeTable`).
- `crates/cleaner/build.rs` calls `known_tools::generate`, which validates the JSON and writes `known_tools.rs`
  (`ENTRIES`) and `known_tools_hashes.bin` to `OUT_DIR`. Only those two files reach the binary.
- `propose.mjs` adds the last `max` (1 to 3) versions of each branch and never removes one.
- Measured on 2026-12-22: 2,223,871 bytes; 39 packages; 30,968 list entries, 9,968 distinct `(path, hash)` pairs, 4,329
  distinct paths, 8,394 hashes (0.56 MB). Interning paths and pairs is estimated at 1.03 MB.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `scripts/known-tools/lib.mjs` | builds and serializes the table | writes schema 2 | `buildTable` |
| `scripts/known-tools/propose.mjs` | adds versions | also removes, and pins the date | `select`, `propose` |
| `crates/cleaner/build_support/known_tools.rs` | validates and generates code | reads schema 2, same output | `generate` |
| `crates/cleaner/src/verify/known.rs` | loads the embedded table | tests only | `include!` |
| `scripts/known-tools/pick-node-zip.mjs` | reads the keys of `tools` | none: keys do not change | `ci.yml` |
| `.github/workflows/known-tools.yml` | weekly PR | text of the PR body | `open-pr` job |

## Existing conventions

- Deterministic output: same content, same bytes; CI regenerates the table and compares it (`update.mjs --check`).
- The build fails on any broken table; messages name the first problem.

## Dependencies and integrations

- No dependency is added. npm, PyPI, GitHub and nodejs.org already give the publication date to `propose.mjs`.

## Risks and unknowns

- Confirmed: the generated Rust source is the only thing the verifier sees, so identical output means identical behaviour.
- A removed version could be proposed again the next week if the minimum kept were lower than `max`.

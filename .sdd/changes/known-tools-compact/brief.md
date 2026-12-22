# Brief: Compact known-tools table and one-year retention

## Problem

`crates/cleaner/data/known-tools.json` repeats the whole file list of every version. It grows about 0.2 MB per weekly
update, and has already hit its size cap once (PR #45 raised it from 2 to 4 MiB). Nothing is ever removed from it.

## Desired outcome

The same verified files and hashes in less than half the bytes, and a list that stops growing without end: a version
leaves only when it is over 12 months old and is not one of the last 3 of its branch.

## In scope

- Format of the table (schema 2), its generator (`scripts/known-tools`) and its build-time reader (`build_support`).
- Retention rule in the weekly proposal, with the publication date pinned in `versions.json`.
- Threat model (es/en), changelog, text of the weekly PR.

## Out of scope

- The verifier (`verify::known` and callers), the interface, and the code embedded in the binary: they must not change.
- The 4 MiB cap, the 7-day minimum age and the `max` of each source.

## Constraints and risks

- The table decides which external tool runs as "verified": a mistake here is a security failure.
- A version that leaves (both variants, for npm) shows as "unknown version": manual runs ask, unattended runs skip it.

## Open questions

- None.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-22 Proposal accepted by the user, whose literal answer is quoted at the end:

  > Cambiar el formato de la tabla de herramientas conocidas para no repetir las listas de ficheros, y quitar solo las versiones con más de 12 meses dejando siempre al menos las 3 últimas de cada rama; el tope se queda en 4 MiB. (Respuesta: «si dale»)

# Implementation plan: Spacewise 0.8.0: qué ha cambiado el disco, en Resumen

## Approach

El bloque sale de `UsageHistory.tsx` a `DiskChanges.tsx`; la lectura del historial, compartida, a
`useScanHistory.ts`. Resumen lo pinta con la fecha del análisis a la vista y solo si coincide con el
último extracto. `Shell` pasa la navegación al mapa a Resumen en vez de a Historial.

## Ordered tasks

- [x] T1 — Bloque en Resumen y fuera de Historial (REQ-001, REQ-002, REQ-003, REQ-004)
  - Files or modules: src/features/history, src/features/summary/SummaryScreen.tsx, src/app/Shell.tsx
  - Verification: vitest, tsc, eslint
  - Depends on: none
- [x] T2 — Datos de ejemplo coherentes, pruebas y e2e en los dos temas (REQ-001, REQ-002, REQ-003)
  - Files or modules: src/ipc/mock.ts, e2e/disk-changes.spec.ts
  - Verification: vitest, playwright
  - Depends on: T1
- [x] T3 — Guías, CHANGELOG, capturas y versión (REQ-005)
  - Files or modules: docs, CHANGELOG.md, README*.md, manifiestos
  - Verification: check:scripts
  - Depends on: T1

## Test strategy

- Unit: vitest del bloque y de la navegación.
- Integration: App con el simulador.
- End-to-end or manual: Playwright completo; recorrido de la app publicada.
- Security and secret scanning: personal-security-check antes del commit.

## Migration and compatibility

- Solo interfaz: ni IPC, ni formato, ni ajustes cambian.

## Plan review

- [x] Every requirement maps to at least one task and verification step.
- [x] Risky or destructive operations have safeguards and rollback.
- [x] Dependencies and configuration changes are explicit.
- [x] The plan does not include unrelated work.

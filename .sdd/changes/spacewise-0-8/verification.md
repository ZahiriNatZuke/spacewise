# Verification: Spacewise 0.8.0: qué ha cambiado el disco, en Resumen

## Environment

- Revision: rama feat/changes-in-summary, PR #43
- Relevant runtime and tool versions: pnpm 11.17.0, Playwright 1.65.1 (Chromium), WebView2 de Windows 11 para la app compilada

## Evidence

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Bloque en Resumen, enlaces y navegación | pass | `disk-changes.test.tsx`, `navigation.test.tsx`, `e2e/disk-changes.spec.ts` (claro, oscuro, ventana pequeña, teclado); app compilada sobre D: con dos análisis: una carpeta nueva de 2 GB sale con «+2 GB», se abre en el mapa y sigue al reabrir la app sin analizar |
| REQ-002 | Historial sin el bloque | pass | `usage-history.test.tsx`, `history.test.tsx`, e2e y app compilada |
| REQ-003 | Solo la comparación del análisis a la vista | pass | `disk-changes.test.tsx`: oculta la anterior mientras se guarda y relee al quedar a la escucha |
| REQ-004 | Fecha y hora | pass | `disk-changes.test.tsx` y app compilada («21 dic 2026, 23:58») |
| REQ-005 | Versión y documentos | pass | `check-exact-versions`, `check-i18n-keys` y pruebas de las cinco guías en verde |

## Commands

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| test | cargo test --workspace && pnpm vitest run --maxWorkers=2 && pnpm test:reports | pass | cargo 1196 ok y 3 ignoradas; vitest 839/839; reports 81/81 |
| e2e | pnpm playwright test --workers=1 | pass | 90/91 en la primera pasada; el fallo era una carrera de `tour.spec.ts`, corregida y repetida 12/12; batería completa en verde en la CI del PR #43 y de `main` |
| lint | cargo clippy -D warnings && eslint | pass | exit 0 en ambos |
| format | cargo fmt --check && prettier --check | pass | exit 0 |
| typecheck | pnpm tsc -b --noEmit | pass | exit 0 |
| supply-chain | check-exact-versions, check-i18n-keys, check-personal-paths, cargo deny | pass | todo ok |
| build | cargo build --workspace && pnpm vite build | pass | cubierto por la compilación release de Tauri |
| package | pnpm tauri build | pass | en local con `--no-bundle`; instalador y firmas los hace el flujo de publicación |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes. (trabajo `secrets` y GitGuardian del PR #43)
- [x] No unrelated changes are present.

## Release

- `v0.8.0` publicada el 2026-12-22 (PR #43, merge 1edfa9d; CI de `main`, recorrido y flujo de publicación en verde).
- `SHA256SUMS` cuadra con los seis ficheros; `verify-signature.mjs` valida el instalador y el zip portable y rechaza un instalador alterado.
- `latest.json` anuncia 0.8.0 con la misma firma que el `.sig`.
- `test-portable.ps1 -RunApp` y `journey.mjs` pasan sobre el zip descargado.
- Authenticode: instalador y los tres exe sin firmar, igual que en 0.7.1; la paridad se mantiene.

## Deviations and residual risk

- La lista enseña también cambios pequeños (de KB), como ya hacía en Historial; no se tocó el criterio.
- El CHANGELOG lleva la fecha en que se preparó (2026-12-21); la publicación fue pasada la medianoche, el 22.

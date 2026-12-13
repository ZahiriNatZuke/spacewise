# Verification: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Environment

- Revision: rama `fix/0.3.1-cleanup-honesty`, sobre a27bed7
- Relevant runtime and tool versions: Windows 11 (26200), Node 24.18, pnpm 11.17, Rust estable del repo

## Evidence

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Prueba de `tests/child_env.rs` por herramienta y fichero | pass | cargo test: 0 fallos |
| REQ-002 | Pruebas del `.yarnrc` con lista cerrada | pass | cargo test: 0 fallos |
| REQ-003 | Pruebas de la vista previa y de CleanupView; revisión abierta en la app real | pass | «Herramienta verificada» y «Versión desconocida» con su motivo |
| REQ-004 | Pruebas de `tests/clean.rs`, ResultsPanel e Historial | pass | cargo test y vitest: 0 fallos |
| REQ-005 | Pruebas de `cleaned.rs` y `tests/saved.rs`; app real | pass | Aviso «Después de ese análisis limpiaste 5,2 GB / 20,6 GB» en C: y D: |
| REQ-006 | Pruebas de la barra en summary.test.tsx | pass | vitest: 0 fallos |
| REQ-007 | Prueba de feedback.test.tsx; app real | pass | «cargando en Explorar: 1» al cambiar de vista |
| REQ-008 | Pruebas de `seed.rs` y de migración de tareas | pass | cargo test: 0 fallos |
| REQ-010 | Prueba de la lista; app real | pass | La lista muestra solo C: y D: |
| REQ-011 | Capturas de la app real | pass | Anillos, anillo interior y foco, a 1100 x 720 |
| REQ-012 | Pruebas de `pnpm_store` y `verify.rs`; pnpm 10.33 y 11.17 reales sobre almacenes de prueba (`the_real_pnpm_prunes_a_held_store`) | pass | Borra lo no enlazado, conserva lo enlazado. La app real elige pnpm 10 para `v10`. Falta la limpieza del almacén del usuario: pide su aprobación |
| REQ-009 | Descarga sin cuenta de los 7 ficheros, sumas, firmas e instalación | pass | SHA256SUMS y minisign bien, alterado rechazado, `latest.json` con la misma firma; instalador y portable sin Authenticode los dos; app 0.3.1 instalada sin errores |

## Commands

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| build | `cargo build --workspace && pnpm vite build` | pass | salida 0, 2026-12-13 |
| package | `pnpm tauri build` | pass | `pnpm tauri build --no-bundle`, salida 0; los instaladores los hace la CI de la release |
| test | `cargo test --workspace && pnpm vitest run --maxWorkers=2` | pass | salida 0, 2026-12-13 |
| e2e | `pnpm playwright test --workers=1` | pass | salida 0, 2026-12-13 |
| lint | `cargo clippy --workspace --all-targets -- -D warnings && pnpm eslint . --max-warnings 0` | pass | salida 0, 2026-12-13 |
| format | `cargo fmt --all -- --check && pnpm prettier --check .` | pass | salida 0, 2026-12-13 |
| typecheck | `pnpm tsc -b --noEmit` | pass | salida 0, 2026-12-13 |
| supply-chain | `node scripts/check-exact-versions.mjs && node scripts/check-i18n-keys.mjs && node scripts/check-personal-paths.mjs && cargo deny check` | pass | salida 0, 2026-12-13 |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes.
- [x] No unrelated changes are present.

## Deviations and residual risk

- Una prueba de tareas programadas falló una vez por un fichero retenido un instante; el borrado ahora reintenta.
- Un `pnpm.exe` suelto que no diga su versión ya no limpia almacenes: la revisión dice qué pnpm falta.
- Riesgo residual 14 del modelo de amenazas (cambio del almacén durante la limpieza).

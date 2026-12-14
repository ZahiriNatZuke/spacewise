# Implementation plan: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Approach

La lista de ficheros que bloquean pasa a depender de la herramienta. `Runner::preview` usa la misma función que `run`, así
que la revisión y la ejecución no pueden discrepar salvo que el disco cambie en medio. Lo limpiado se deduce del registro de
operaciones que ya existe (registros posteriores al fin del análisis), sin formato ni estado nuevo en disco.

## Ordered tasks

- [x] T1 — Bloqueo por herramienta y excepción del `.yarnrc` del perfil (REQ-001, REQ-002)
  - Files or modules: `crates/cleaner/src/child_env.rs`, `crates/cleaner/tests/child_env.rs`, `docs/security/threat-model*.md`
  - Verification: `cargo test -p spacewise-cleaner`
  - Depends on: none
- [x] T2 — Bloqueo en la vista previa y motivos como códigos (REQ-003, REQ-004)
  - Files or modules: `crates/cleaner/src/command.rs`, `verify/reason.rs`, `src-tauri/src/ipc/clean.rs`, `crates/cli/src/plan.rs`, contratos
  - Verification: `cargo test --workspace`
  - Depends on: T1
- [x] T3 — Revisión y resultado en la UI (REQ-003, REQ-004)
  - Files or modules: `src/features/cleanup`, `src/features/history`, `src/i18n`
  - Verification: `pnpm vitest run`
  - Depends on: T2
- [x] T4 — `get_cleaned_since` y `cleaned_bytes` en los guardados (REQ-005, REQ-006)
  - Files or modules: `src-tauri/src/ipc/cleaned.rs`, `saved.rs`, `commands.rs`, `main.rs`
  - Verification: `cargo test -p spacewise`
  - Depends on: none
- [x] T5 — Estado, barra y avisos en la UI (REQ-005, REQ-006)
  - Files or modules: `src/app/state.tsx`, `src/features/summary`
  - Verification: `pnpm vitest run`
  - Depends on: T4
- [x] T6 — Indicador de carga (REQ-007)
  - Files or modules: `src/features/summary/SummaryScreen.tsx`, `src/app/Shell.tsx`
  - Verification: `pnpm vitest run`
  - Depends on: T5
- [x] T7 — Riesgo de las carpetas de proyectos (REQ-008)
  - Files or modules: `docs/rules/disk-rules-seed.json` y sus pruebas
  - Verification: `cargo test --workspace`
  - Depends on: none
- [x] T9 — Unidad virtual de la nube fuera de la lista y trazo de los gráficos (REQ-010, REQ-011)
  - Ficheros: `src/app/state.tsx`, `src/features/explorer/{layout.ts,Explorer.tsx,explorer.css}`.
  - Verificación: vitest y capturas de la app real.

- [x] T10 — Cada almacén de pnpm con su pnpm (REQ-012)
  - Ficheros: `crates/cleaner/src/{pnpm_store.rs,command.rs,plan.rs,verify/corepack.rs}`, `crates/cli/src/plan.rs`,
    `src-tauri/src/ipc/clean.rs`, `docs/rules/disk-rules-seed.json`.
  - Verificación: pruebas de Rust y limpieza real.

- [x] T8 — Versión, notas, PR, release y comprobación (REQ-009)
  - Files or modules: `Cargo.toml`, `package.json`, `tauri.conf.json`, `CHANGELOG.md`
  - Verification: CI en verde, sumas y firmas de lo publicado
  - Depends on: T1, T2, T3, T4, T5, T6, T7

## Test strategy

- Unit: bloqueo por herramienta, motivos, reductor, barra.
- Integration: IPC con backend de prueba, contratos Rust y TypeScript.
- End-to-end or manual: app compilada contra esta PC, con una limpieza real de una caché de herramienta.
- Security and secret scanning: revisor de seguridad sobre T1 y T2; `check-personal-paths`.

## Migration and compatibility

- Campos y comando aditivos. Las tareas programadas que incluían `node-modules-projects` dejan de limpiarla, porque en
  desatendido solo se admiten reglas seguras.

Rollback: la 0.3.1 no migra datos; volver a la 0.3.0 solo pierde los avisos nuevos. El registro de operaciones gana el
resultado `command_ran:error`, que la 0.3.0 lee como «Comando ejecutado».

Revisión adversarial (2026-12-13): 1 bloqueante (una herramienta fallida contaba como limpiada) y 4 importantes
(resultados parciales, tope de la barra, reglas de administrador, letra de discos extraíbles), incorporados en REQ-005 y
REQ-006 con su prueba. `uv.toml` y `NuGet.Config` en carpetas superiores quedan como riesgo residual en el modelo de amenazas.

## Plan review

- [x] Every requirement maps to at least one task and verification step.
- [x] Risky or destructive operations have safeguards and rollback.
- [x] Dependencies and configuration changes are explicit.
- [x] The plan does not include unrelated work.

# Implementation plan: Spacewise 0.4.2: vista de terminal en vivo y resultados honestos al parar

## Approach

El bucle de espera de `spawn_capture` ya mira el proceso cada 200 ms en el hilo que llama. Los lectores dejan
lo nuevo en un búfer compartido y ese bucle lo entrega a un observador (`RunExpectation::live`), sin hilos
nuevos. `LiveText` limpia el texto y guarda las últimas líneas. La app emite `cleanup://output` con la cola
entera cada vez: perder un evento no deja la vista a medias.

## Ordered tasks

- [x] T1 — Salida en vivo y límite por inactividad en el motor (REQ-001, REQ-003, REQ-007, REQ-008)
  - Files or modules: `crates/cleaner/src/{live,command,engine,ffi/process}.rs` y sus pruebas
  - Verification: cargo test -p spacewise-cleaner
  - Depends on: none
- [x] T2 — Evento `cleanup://output` y ganancia de una herramienta parada (REQ-001, REQ-003, REQ-005)
  - Files or modules: `src-tauri/src/ipc/{clean,commands}.rs`, contrato
  - Verification: cargo test de la app
  - Depends on: T1
- [x] T3 — Vista de terminal, aviso de uv y resultado honesto (REQ-001, REQ-002, REQ-003, REQ-005, REQ-006)
  - Files or modules: `src/features/cleanup`, `src/app/state.tsx`, `src/ipc`, `src/i18n`
  - Verification: vitest
  - Depends on: T2
- [x] T4 — Barra de vaciado alineada (REQ-004)
  - Files or modules: `src/features/cleanup/feed.css`
  - Verification: captura de pantalla
  - Depends on: none
- [x] T5 — Versión 0.4.2, CHANGELOG y guías (REQ-001, REQ-005, REQ-007)
  - Files or modules: manifiestos, `CHANGELOG.md`, `docs/`
  - Verification: scripts de comprobación
  - Depends on: T3, T4

- [x] T6 — Un análisis en memoria por disco, en el motor y en la pantalla (REQ-009, REQ-010, REQ-011)
  - Files or modules: `src-tauri/src/ipc/scan.rs`, `src/app/{state,Shell}.tsx`, `src/ipc/mock.ts`
  - Verification: cargo test de la app, vitest `drive-switch`, e2e `wide`
  - Depends on: none
- [x] T7 — Ancho completo y columnas fijas (REQ-012, REQ-013)
  - Files or modules: `cleanup.css`, `cloud.css`, `history.css`, `schedule.css`, `ChooseScreen.tsx`
  - Verification: e2e `wide`
  - Depends on: none
- [x] T8 — Esperas que se ven (REQ-014, REQ-015, REQ-016)
  - Files or modules: `ChooseScreen.tsx`, `useToolCheck.ts`, `StateMessage.tsx`, `SummaryScreen.tsx`
  - Verification: vitest
  - Depends on: T3

- [x] T9 — Formulario de programar con espaciado uniforme (REQ-017)
  - Files or modules: `src/features/schedule`
  - Verification: e2e `wide`
  - Depends on: none

- [x] T10 — Selector de hora y formulario a dos columnas fijas (REQ-017, REQ-018)
  - Files or modules: `src/components/TimeField.tsx`, `src/features/schedule`
  - Verification: vitest, e2e `wide`
  - Depends on: T9

- [x] T11 — Ajustes en una sola pantalla (REQ-019)
  - Files or modules: `src/features/settings`
  - Verification: vitest, e2e `wide`
  - Depends on: none

- [x] T12 — Historial con gráficos, nombres y columnas firmes (REQ-020, REQ-021, REQ-022)
  - Files or modules: `src/features/history`, `src-tauri/src/ipc/oplog.rs`
  - Verification: cargo test, vitest, e2e `wide`
  - Depends on: none

- [x] T13 — Cargador de la marca, barras vivas y Explorar al alternar (REQ-016, REQ-023)
  - Files or modules: `src/components/{Loader,ProgressBar}.tsx`, `src/styles/global.css`, `src/app/drive-switch.test.tsx`
  - Verification: vitest
  - Depends on: T8

## Test strategy

- Unit: limpieza del texto en vivo, reductor y resultados.
- Integration: herramienta falsa que escribe, calla y trabaja.
- End-to-end or manual: app de prueba en el escritorio oculto, con capturas.
- Security and secret scanning: salida no fiable, tope de tamaño, sin registro.

## Migration and compatibility

- Evento nuevo; los demás contratos no cambian. Sin datos guardados que migrar.

## Plan review

- [x] Every requirement maps to at least one task and verification step.
- [x] Risky or destructive operations have safeguards and rollback.
- [x] Dependencies and configuration changes are explicit.
- [x] The plan does not include unrelated work.

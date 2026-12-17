# Implementation plan: Spacewise 0.4.1: comandos claros y cifras honestas en las guías

## Approach

Separar en el modelo de reglas el comando copiable (`command`) de los pasos (`steps_es`/`steps_en`)
y llevar los pasos hasta la UI por `CandidateDto`. Para los comandos que la app lanza, calcular en
`Runner::preview` una segunda línea, `manual_line`, pensada para PowerShell, y usarla solo donde la
persona tiene que actuar. Reescribir las reglas afectadas del seed y blindarlas con un test sobre el
seed real.

## Ordered tasks

- [x] T1 — `steps_es`/`steps_en` en `Rule`, validación de guías (REQ-001, REQ-002)
  - Files or modules: crates/rules/src/model.rs, crates/rules/tests/seed.rs
  - Verification: cargo test -p spacewise-rules
  - Depends on: none
- [x] T2 — Reescribir reglas del seed: Playwright, Hugging Face, JetBrains y guías (REQ-001, REQ-007, REQ-008, REQ-009, REQ-010)
  - Files or modules: docs/rules/disk-rules-seed.json, crates/rules/tests/seed.rs
  - Verification: cargo test -p spacewise-rules
  - Depends on: T1
- [x] T3 — `manual_line` en LaunchPlan, PlannedCommand y PreviewCommandDto (REQ-004)
  - Files or modules: crates/cleaner/src/command.rs, crates/cleaner/src/plan.rs, src-tauri/src/ipc/clean.rs
  - Verification: cargo test -p spacewise-cleaner y del crate de la app
  - Depends on: none
- [x] T4 — Pasos en CandidateDto y UI (REQ-003)
  - Files or modules: src-tauri/src/ipc/read.rs, src/ipc/types.ts, src/ipc/mock.ts, src/features/cleanup/*
  - Verification: vitest
  - Depends on: T1
- [x] T5 — Revisión: sin «Copiar» en lo que corre la app y cifras en orden (REQ-005, REQ-006)
  - Files or modules: src/features/cleanup/ReviewScreen.tsx, src/i18n/es.json, src/i18n/en.json
  - Verification: vitest
  - Depends on: T3
- [x] T6 — Comprobar herramientas en la pantalla de elegir (REQ-011)
  - Files or modules: src/features/cleanup/useToolCheck.ts, ChooseScreen.tsx, feed.css, src/i18n/*
  - Verification: vitest cleanup-flow
  - Depends on: T3
- [x] T7 — Candado y Detener en el lanzador (REQ-012)
  - Files or modules: crates/cleaner/src/ffi/process.rs, command.rs, engine.rs, dry_run.rs
  - Verification: cargo test -p spacewise-cleaner
  - Depends on: none
- [x] T8 — Medición por elemento, lista en vivo y cifras exactas (REQ-013)
  - Files or modules: crates/cleaner/src/engine.rs, src-tauri/src/ipc/clean.rs, src/features/cleanup/RunFeed.tsx, results-model.ts
  - Verification: cargo test (cleaner, app), vitest cleanup-flow
  - Depends on: T7
- [x] T9 — Capacidad de la Papelera, aviso previo, desbordamiento y vaciado visible (REQ-014, REQ-015)
  - Files or modules: crates/cleaner/src/recycle_bin.rs, ffi/recycle_probe.rs, src-tauri/src/ipc/clean.rs, ReviewScreen.tsx, ResultsPanel.tsx, RecycleBin.tsx
  - Verification: cargo test, contrato IPC, vitest cleanup-flow
  - Depends on: T8
- [x] T10 — Casilla del aviso de borrado definitivo y disco del resultado (REQ-016, REQ-017)
  - Files or modules: src-tauri/src/ffi/dialogs.rs, ResultsPanel.tsx
  - Verification: cargo test -p spacewise-app, vitest, app instalada
  - Depends on: none
- [x] T11 — Cambio de disco y vistas de nube (REQ-018)
  - Files or modules: src/app/state.tsx, src/app/Shell.tsx
  - Verification: vitest src/app
  - Depends on: none
- [x] T12 — Google Drive, USB/externos y Explorar (REQ-019, REQ-020)
  - Files or modules: crates/scanner, src-tauri/src/ipc/scan.rs, src/features/summary, src/features/explore
  - Verification: cargo test, vitest
  - Depends on: none
- [x] T13 — Diseño adaptable, barra de título, cargas animadas (REQ-021)
  - Files or modules: src/styles/*, feature css, TitleBar.tsx, src-tauri/src/window.rs, ffi/system_menu.rs, capabilities/main.json
  - Verification: vitest, cargo test, app real
  - Depends on: none
- [x] T14 — Revisión de textos es/en (REQ-022)
  - Files or modules: src/i18n/es.json, src/i18n/en.json
  - Verification: vitest src/i18n, revisión
  - Depends on: T6, T9, T12
- [x] T15 — Entrecomillado seguro de lo que se pega (REQ-023)
  - Files or modules: crates/cleaner/src/command.rs
  - Verification: cargo test -p spacewise-cleaner y parser real de PowerShell
  - Depends on: T3

## Test strategy

- Unit: seed real, validación de reglas, `manual_line`.
- Integration: contrato IPC (Rust y TS).
- End-to-end or manual: app instalada por CDP en escritorio oculto.
- Security and secret scanning: personal-security-check antes del commit.

## Migration and compatibility

- Campos nuevos opcionales; planes guardados no incluyen comandos, así que no hay migración.

## Plan review

- [x] Every requirement maps to at least one task and verification step.
- [x] Risky or destructive operations have safeguards and rollback.
- [x] Dependencies and configuration changes are explicit.
- [x] The plan does not include unrelated work.

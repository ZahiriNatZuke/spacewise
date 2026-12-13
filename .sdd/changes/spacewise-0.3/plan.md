# Implementation plan: Spacewise 0.3.0

## Approach

Un cambio SDD sobre `main` (7b662ba), con trabajo en paralelo en dos sitios:

- **Nube (Linux)**: todo lo que se escribe y se comprueba con `cargo check`/`clippy` para
  `x86_64-pc-windows-msvc`, vitest, eslint y tsc. Cada frente es una rama y un PR contra `main`; CI de
  `windows-latest` corre los `cargo test`. Se fusiona con CI verde.
- **PC del usuario (Windows, la PC de pruebas)**: lo que necesita Windows real, admin/UAC, OneDrive, Google
  Drive, USB, red o medir rendimiento; también los `cargo test` que no corren en CI (sandbox con junctions,
  ACL) y las pruebas manuales. La sesión de la PC trabaja en ramas propias y abre sus PRs.

Reglas comunes: commits y PRs en inglés; versiones exactas; sin dependencias nuevas salvo que una tarea lo
justifique en «Dependencias nuevas»; nada de tags (el tag `v0.3.0` lo empuja la sesión de la PC cuando el
usuario lo pida); comandos pesados en la PC con `pesado.sh`.

Cada tarea posee sus ficheros; si dos tareas tocan el mismo, la segunda espera a que la primera se fusione.

## Ordered tasks

### Grupo 0 — Diseño (antes de implementar)

- [x] T0 — Spec, research, plan y modelo de amenazas de la 0.3.0 aprobados por el usuario (REQ-081 a REQ-101)
  - Files or modules: `.sdd/changes/spacewise-0.3/*`, `docs/security/threat-model.md`, `docs/security/threat-model.en.md`
  - Verification: el usuario aprueba los gates spec y plan; preguntas Q1–Q4 contestadas
  - Where: nube

- [ ] T-PC0 — Mediciones previas en la PC (sin cambiar código): tamaño del `Tree` de C: y D: en memoria y
  serializado en crudo con un binario de prueba; estado de OneDrive (raíces de `SyncRootManager`, proveedor,
  cuántos GB hidratados y sincronizados); modo de Google Drive (stream o espejo) y tamaño de la caché de
  `DriveFS`; si hay USB NTFS y recurso SMB para probar; `UsnJournalID` de C: y D:. (REQ-082, REQ-087, REQ-094)
  - Verification: informe en `.sdd/changes/spacewise-0.3/research-pc.md` (sin rutas personales: `%USERPROFILE%`)
  - Where: PC. Puede empezar ya: no cambia el producto.

### Grupo A — Último escaneo completo (nube)

- [ ] T1 — Formato `.sws`: serializar y validar el `Tree` con la Compression API y SHA-256 de CNG; escritura
  atómica (REQ-082, REQ-085)
  - Files or modules: `crates/scanner/src/persist.rs` (nuevo), `crates/scanner/src/ffi/compress.rs` (nuevo), `crates/scanner/tests/persist.rs`
  - Depends on: T0
- [ ] T2 — Motor y IPC: guardar al terminar, `list_saved_scans`, `load_saved_scan`, `scan_id` de solo lectura,
  rechazo de limpieza (REQ-083, REQ-084, REQ-080 reescrito)
  - Files or modules: `src-tauri/src/state.rs`, `src-tauri/src/ipc/{scan,read,clean}.rs`, `src-tauri/src/data_dir.rs`
  - Depends on: T1
- [ ] T3 — UI: Resumen con guardados, Explorar el guardado, aviso «Vuelve a analizar para limpiar», Ajustes con
  tamaño y borrado; quitar `folder-map.ts` y migrar `localStorage` (REQ-083, REQ-084, REQ-085)
  - Files or modules: `src/features/summary/*`, `src/features/explorer/*`, `src/features/settings/*`, `src/app/Shell.tsx`, `src/i18n/*.json`, `docs/privacy.*.md`, `docs/guide.*.md`
  - Depends on: T2 (contrato), puede empezar con el contrato fijado en T2

### Grupo B — Historial (nube)

- [ ] T4 — Extractos por escaneo, rotación a 30 y crecimiento entre escaneos (REQ-086)
  - Files or modules: `crates/scanner/src/digest.rs` (nuevo), `src-tauri/src/ipc/history.rs` (nuevo), `src/features/history/*`
  - Depends on: T0

### Grupo C — Modo experto, exclusiones y duplicados (nube)

- [ ] T5 — Niveles en la lista protegida (REQ-089, REQ-030 reescrito, REQ-018 reescrito)
  - Files or modules: `crates/rules/src/protected.rs`, `crates/rules/tests/protected_tiers.rs`
  - Depends on: T0
- [ ] T6 — Modo experto: ajuste no persistente, confirmación nativa, orden «Enviar a la Papelera» por ids de
  nodo con revalidación, log (REQ-090, REQ-091)
  - Files or modules: `crates/cleaner/src/manual.rs` (nuevo), `src-tauri/src/ipc/expert.rs` (nuevo), `src/features/explorer/*`, `src/features/settings/*`
  - Depends on: T5, T2
- [ ] T7 — Exclusiones con patrones (REQ-097)
  - Files or modules: `crates/rules/src/exclusions.rs` (nuevo), `src-tauri/src/settings.rs`, `src/features/settings/*`
  - Depends on: T0
- [ ] T8 — Duplicados: búsqueda por tamaño y SHA-256 parcial/completo, grupos y envío a la Papelera dejando
  una copia (REQ-095, REQ-096)
  - Files or modules: `crates/scanner/src/dupes.rs` (nuevo), `crates/cleaner/src/dupes.rs` (nuevo), `src-tauri/src/ipc/dupes.rs` (nuevo), `src/features/duplicates/*` (nuevo)
  - Depends on: T5, T7

### Grupo D — Nube de archivos (nube escribe, PC prueba)

- [ ] T9 — Raíces de sincronización, uso local/nube, Google Drive y caché de `DriveFS` (REQ-087)
  - Files or modules: `crates/scanner/src/cloud.rs`, `crates/scanner/src/syncroots.rs` (nuevo), `src-tauri/src/ipc/read.rs`, `src/features/summary/*`
  - Depends on: T0, T-PC0
- [ ] T10 — Deshidratar OneDrive (REQ-088, REQ-033 ampliado)
  - Files or modules: `crates/cleaner/src/dehydrate.rs` (nuevo), `crates/cleaner/src/ffi/cfapi.rs` (nuevo), `src-tauri/src/ipc/clean.rs`
  - Depends on: T9
- [ ] T-PC4 — Prueba manual de T9 y T10 con OneDrive y Google Drive reales
  - Where: PC

### Grupo E — Fase 2 (PC)

- [x] T-PC2 — Crate `helper` y binario `spacewise-helper.exe`: tubería con ACL, protocolo cerrado, UAC,
  ejecución de las 16 reglas con admin (REQ-092, REQ-093, REQ-022 ampliado) + `docs/security` F9
  - Files or modules: `crates/helper/` (nuevo), `src-tauri/src/helper_client.rs` (nuevo), `src-tauri/tauri.conf.json` (recurso), `.github/workflows/release.yml` (incluir el binario)
  - Depends on: T0
  - Where: PC (UAC y admin)
- [ ] T-PC3 — Escaneo por MFT y rescaneo por USN sobre el `.sws` (REQ-094)
  - Estado: hecho y probado sobre un `Tree`; falta que `Platform::saved_base` lea el `.sws` cuando T1 esté fusionado
  - Files or modules: `crates/scanner/src/mft.rs`, `crates/scanner/src/usn.rs` (nuevos), comandos del ayudante
  - Depends on: T1, T-PC2
  - Where: PC

### Grupo F — Fase 3 restante (nube escribe, PC prueba)

- [ ] T11 — USB con NTFS accionable y unidades de red solo lectura (REQ-098, REQ-099)
  - Files or modules: `crates/scanner/src/volumes.rs`, `crates/cleaner/src/revalidate.rs`, `src-tauri/src/ipc/read.rs`
  - Depends on: T0
- [ ] T12 — Portable con tareas y actualización (REQ-100, REQ-101, REQ-079 ampliado)
  - Files or modules: `crates/scheduler/src/*`, `src-tauri/src/updater.rs`, `src-tauri/src/portable_update.rs` (nuevo)
  - Depends on: T0
- [ ] T-PC5 — Prueba manual de T11 con USB NTFS y recurso SMB
  - Where: PC
- [ ] T-PC6 — Prueba manual de T12 y de REQ-081 con una actualización real
  - Where: PC

### Grupo H — Revisión de UI

- [x] T15 — Revisión de UI del 2026-12-12: barra fijada al desplazarse, orden por la barra y cabeceras que
  ordenan en el Resumen (REQ-102, REQ-103, REQ-104, REQ-015 ampliado)
  - Files or modules: `src/features/summary/StowBar.tsx`, `SummaryScreen.tsx`, `Recommendations.tsx`,
    `model.ts`, `summary.css`, `src/features/cleanup/CandidateTable.tsx`, `candidate-sort.ts` (nuevo),
    `candidate-table.css`, `src/i18n/*.json`
  - Verification: `table-order.test.tsx` y `summary.test.tsx` en verde; manual en la PC (desplazamiento, temas,
    «Reducir animaciones»)
  - Where: nube

### Grupo I — Corrección de la prueba en la PC

- [x] T-FIX-SCHED — La limpieza programada usa la carpeta de proyectos de Ajustes y solo limpia lo aprobado, con
  el freno de lo aprobado (REQ-105, REQ-068 ampliado)
  - Files or modules: `crates/rules/src/resolve.rs`, `crates/rules/src/exclusions.rs`, `crates/cli/src/plan.rs`,
    `crates/cli/src/scheduled.rs`, `crates/cleaner/src/scheduled_store.rs`, `crates/cleaner/src/unattended.rs`,
    `src-tauri/src/scheduled_ipc.rs`, `src-tauri/src/ipc/scan.rs`, `src/features/schedule/SchedulePanel.tsx`,
    `src/ipc/*`, `src/i18n/*.json`
  - Verification: tests de Rust y vitest de REQ-105 en verde en CI
  - Where: nube
- [ ] T-PC7 — Prueba manual de REQ-105: tarea «limpiar» guardada tras analizar con una carpeta de proyectos
  elegida; la ejecución solo mueve lo aprobado; una tarea de la 0.2.x sale como saltada con su aviso
  - Where: PC

### Grupo G — Cierre

- [ ] T13 — Versión 0.3.0 (Cargo, package.json, tauri.conf.json, lock), CHANGELOG con la 0.2.1 dentro, guías
  es/en, `verification.md` con cada REQ, CI verde y PR fusionado
  - Depends on: todas
- [ ] T-PC1 — Prueba final en la PC: escaneo de C: y D:, tamaño y tiempo del `.sws`, reinicio y exploración,
  memoria pico (REQ-082, REQ-083, NFR)
  - Where: PC
- [ ] T14 — Avisar de que la 0.3.0 está lista para su tag (el tag lo empuja la PC cuando el usuario lo pida)

## Paralelismo

- Ya: T0 (nube) y T-PC0 (PC).
- Tras aprobar T0: en la nube A (T1→T2→T3), B (T4), C (T5, T7 en paralelo; luego T6 y T8), F (T11, T12); en la
  PC T-PC2 y, cuando T1 esté fusionado, T-PC3. D (T9→T10) arranca con el informe de T-PC0.
- Ficheros compartidos y su dueño: `src-tauri/src/ipc/read.rs` (T2, luego T9, luego T11), `ipc/clean.rs` (T2,
  luego T10), `src/features/settings/*` (T3, luego T6, luego T7), `src/i18n/*.json` (cada PR añade claves; se
  resuelven conflictos al fusionar en orden).

## Dependencias nuevas

Ninguna prevista: compresión con la Compression API de Windows y hash con CNG mediante `windows-sys` (ya en el
workspace; se añaden features). Si una tarea necesita un crate nuevo, se anota aquí con su motivo antes.

## Test strategy

- Unidad y sandbox en Rust para formato, validación, niveles, revalidación, duplicados, exclusiones, USN y
  protocolo del ayudante (CI `windows-latest`).
- Vitest para UI y contrato.
- Manual en la PC: T-PC1 a T-PC7.

## Riesgos

- Tamaño del `.sws` de C: mayor de lo estimado → T-PC0 lo mide antes de cerrar el formato.
- El ayudante elevado es código con admin: revisión de seguridad dedicada antes de fusionar T-PC2.
- Conflictos en ficheros compartidos → orden de dueños de arriba.

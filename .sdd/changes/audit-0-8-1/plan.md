# Implementation plan: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Approach

Cada hallazgo ya trae fichero, línea, escenario y arreglo propuesto en `findings/<parte>.md`. El trabajo se reparte en
paquetes **por propiedad de ficheros**, no por tema. Cada arreglo empieza por una prueba que falla con el código de hoy
(es además la confirmación del hallazgo) y termina con esa prueba en verde. Si al escribir la prueba el hallazgo no se
reproduce, no se toca el código: se anota en `verification.md` como descartado con la evidencia.

La revisión del plan (2026-12-23, juez independiente, dos pasadas) encontró siete bloqueantes y después tres más; todos
están incorporados aquí y en `spec.md`. Lo que cambia respecto al primer borrador: una tarea T0 de la sesión principal fija antes que nadie los tipos
y textos compartidos; los paquetes de Rust van por carriles en serie dentro de un mismo crate; y varios ficheros cambian
de dueño.

### Carriles

Todos trabajan en el mismo árbol. Dentro de un carril las tareas van en serie; los carriles van en paralelo.

- **Sesión principal:** T0, después coordina, y al final T11 y T12.
- **Carril de reglas y limpieza** (`crates/rules`, `crates/cleaner`): T1 → T2.
- **Carril de análisis y CLI:** T3 → T4.
- **Carril de la app** (`src-tauri/src`, `crates/scheduler`): T5 → T6 (T6 espera también a T4).
- **Carriles sueltos:** T7 (instalador, comprobaciones, Worker), T8 y T9 (interfaz), T10 (documentos y textos).

Un carril puede ver unos minutos la compilación rota por un fichero a medias de otro (la app depende de todos los
crates): se espera y se repite, como dice `impl-brief.md`. Ninguna tarea cambia la firma pública de una función que usa
otro carril sin que esté en el contrato de abajo.

### Contrato entre paquetes (lo deja hecho T0; Rust y TypeScript usan estos nombres tal cual)

- **Vista previa** (`PreviewSkippedDto.reason`, hoy solo `tool_not_found`): se añaden `excluded_inside` y
  `protected_inside` (REQ-001) y `missing` (REQ-008). `tool` va vacío cuando no aplica.
- **Lista de archivos de un candidato** (`plan_files`): motivo nuevo `recent` junto a los de protegido y excluido
  (REQ-003). En el motor, un candidato lleva `recent_entries` igual que hoy lleva `excluded_entries` y
  `protected_entries`, y la regla del seed lleva `keep_newer_than_hours` (solo `user-temp`, 24).
- **Actualización** (REQ-029): evento `update://progress` con `{ phase: 'downloading' | 'installing',
  received: number, total: number | null }`; el primero sale cuando la confirmación nativa ya se aceptó. La
  actualización toma el `RunSlot` y el mutex de limpieza antes de descargar, en un hilo propio (un mutex de Windows
  lo suelta el hilo que lo tomó: nunca a través de un `await`); `install_update` y `run_cleanup` responden `Busy`
  cuando el otro lo tiene. El cierre de la ventana distingue «limpiando» de «actualizando».
- **Tareas** (REQ-022): `Outcome::Started` en disco y `started` en `TaskOutcome`; la interfaz decide «en curso» o
  «interrumpida» con `started_utc` y el límite de 2 h. La app no marca visto un `started`.
- **Tareas de otra copia** (REQ-018): `tasks::run` de `crates/cli/src/tasks.rs`, `run_tasks` de `portable.rs` y su
  llamada en `main.rs` son de T6, que por eso empieza cuando T4 ya terminó con el CLI.
- **Cierre con limpieza** (REQ-019): todo en Rust (`CloseRequested`, `prevent_close`, `native_confirm` fuera del hilo
  de la ventana). Textos `dialog.close_cleaning.*` en `crates/cleaner/src/texts`. Token de registro
  `elevated_rule_started`, que Historial y «lo ya limpiado» ignoran.
- **Discos** (REQ-037): sin cambio de contrato; el reductor compara capacidad y etiqueta.
- **Elementos pequeños** (REQ-024): el motor y el simulador ignoran `depth` cuando `small` es cierto.
- **CLI** (REQ-030): orden nueva `spacewise-cli data clear --yes`; el borrado vive en
  `crates/cleaner/src/local_data.rs`, que usan la app y el CLI.

## Ordered tasks

<!-- One checklist item per task: "- [ ] T<n> — title (REQ-NNN, ...)". Close it with [x]; drop it with
"- [-] T<n> ... dropped: <reason>". Every requirement needs at least one task that is not dropped. -->

- [x] T0 — Contrato y piezas compartidas, en la sesión principal (REQ-001, REQ-003, REQ-008, REQ-019, REQ-022, REQ-024, REQ-029, REQ-030)
  - Files or modules: `src/ipc/types.ts`, `src/ipc/client.ts`, `src/ipc/mock.ts`, `src/ipc/__contract__`, `src-tauri/src/ipc/tests/contract.rs`; `Outcome::Started` en `crates/cleaner/src/scheduled_store.rs` y su paso por `scheduled_ipc.rs`; el campo `recent_entries` (vacío) en `crates/rules/src/candidates.rs` y en todos los literales de `Candidate` (también `crates/cli/src/plan.rs`); mover `delete_local_data` de `src-tauri/src/data_dir.rs` a `crates/cleaner/src/local_data.rs` sin cambiar lo que hace; claves nuevas en los cinco catálogos de `src/i18n` y de `crates/cleaner/src/texts`. Solo tipos, variantes, nombres y textos: ningún comportamiento nuevo
  - Verification: `cargo test --workspace`, `pnpm vitest run --maxWorkers=2`, `pnpm tsc -b --noEmit`, `node scripts/check-i18n-keys.mjs`: todo en verde como antes; commit propio antes de lanzar a nadie
  - Depends on: none
- [x] T1 — Reglas y borrado de temporales (REQ-003, REQ-006, REQ-007, REQ-009, REQ-011, REQ-012)
  - Files or modules: `crates/rules/**`, `docs/rules/**`, `crates/cleaner/src/{walk_delete,recycle,dry_run,engine,command,pnpm_store}.rs` y sus pruebas en `crates/cleaner/tests/`; textos de reglas en `src-tauri/src/rule_texts.rs` y `src/features/rule-texts.ts` para las dos reglas nuevas
  - Verification: `cargo test -p spacewise-rules -p spacewise-cleaner`; `node scripts/fixtures/run.mjs`
  - Depends on: T0
- [x] T2 — Duplicados, freno, nube y verificación de herramientas (REQ-002, REQ-004, REQ-005, REQ-008, REQ-010, REQ-013)
  - Files or modules: `crates/cleaner/src/{manual,dupes,unattended,dehydrate,plan}.rs`, `crates/cleaner/src/verify/**`, `crates/cleaner/src/ffi/cfapi.rs` y sus pruebas. De REQ-008, solo la ruta con prefijo en `plan.rs` (`add_file_probing`)
  - Verification: `cargo test -p spacewise-cleaner`
  - Depends on: T1 (mismo crate)
- [x] T3 — Motor de análisis y registro (REQ-014, REQ-015, REQ-016, REQ-017)
  - Files or modules: `crates/scanner/**`, `crates/diaglog/**`
  - Verification: `cargo test -p spacewise-scanner -p spacewise-diaglog`
  - Depends on: T0
- [x] T4 — CLI y resultados de tareas (REQ-001, REQ-020, REQ-021, REQ-022, REQ-030, REQ-054)
  - Files or modules: `crates/cli/**` (menos `tasks.rs`, que es de T6), `crates/cleaner/src/scheduled_store.rs`, `crates/cleaner/src/local_data.rs`, `crates/cleaner/src/texts/*.json`. De REQ-001, la parte del CLI (`plan.rs`); de REQ-030, la orden `data clear`; de REQ-022, escribir `started` y sobrescribirlo
  - Verification: `cargo test -p spacewise-cli`; `cargo test -p spacewise-cleaner scheduled`
  - Depends on: T3 (carril), T0
- [x] T5 — Comandos de la app, ajustes y cierre (REQ-001, REQ-003, REQ-008, REQ-019, REQ-023, REQ-024, REQ-025, REQ-026, REQ-027)
  - Files or modules: `src-tauri/src/ipc/**` (menos `remove_user_tasks` y `remove_portable_tasks` de `ipc/app.rs`, que son de T6), `src-tauri/src/{settings,window,data_dir,state,native_confirm,cleanup}.rs`. De REQ-001 y REQ-008, la vista previa de la app; de REQ-003, el motivo `recent` en `plan_files.rs`; de REQ-024 y REQ-025, el lado Rust
  - Verification: `cargo test -p spacewise-app`
  - Depends on: T0
- [x] T6 — Actualización, portable y tareas de otra copia (REQ-018, REQ-022, REQ-028, REQ-029, REQ-033)
  - Files or modules: `src-tauri/src/{updater,updater_ipc,portable_update,scheduled_ipc,main}.rs`, `crates/scheduler/**`, `crates/cli/src/tasks.rs` con `run_tasks` de `portable.rs` y su llamada en `main.rs`, y `remove_user_tasks` y `remove_portable_tasks` en `src-tauri/src/ipc/app.rs`. De REQ-022, no marcar visto un `started`; de REQ-029, todo el lado Rust, también el `Busy` de `run_cleanup`
  - Verification: `cargo test -p spacewise-app`; `cargo test -p spacewise-scheduler -p spacewise-cli tasks`
  - Depends on: T5 (mismo crate), T4 (comparten `crates/cli`)
- [x] T7 — Instalador, comprobaciones y servicio de informes (REQ-030, REQ-031, REQ-032, REQ-053)
  - Files or modules: `src-tauri/nsis/**`, `scripts/**` (menos `known-tools`), `services/reports/**`. De REQ-030, llamar a `data clear --yes` tras `CheckIfAppIsRunning` y `tasks remove-all`; de REQ-053, solo la prueba del nombre del instalador
  - Verification: `pnpm check:scripts`; `pnpm test:reports`
  - Depends on: T0
- [x] T8 — Interfaz: Limpieza, actualización, armazón, diálogos, Ayuda y estilos (REQ-001, REQ-003, REQ-008, REQ-025, REQ-029, REQ-034, REQ-037, REQ-039, REQ-041, REQ-043, REQ-044, REQ-045, REQ-048, REQ-050, REQ-052)
  - Files or modules: `src/features/{cleanup,update,crash,help}/**`, `src/app/**`, `src/components/**`, `src/styles/**`, `e2e/dialog-keys.spec.ts`, `e2e/buttons.spec.ts`. De REQ-045, «Quitar» en `ReviewScreen`; de REQ-001, REQ-003 y REQ-008, pintar los motivos nuevos; de REQ-025, no releer discos con una lectura en curso; de REQ-052, el estilo único de borrado. No toca `src/ipc/**`
  - Verification: `pnpm vitest run <sus pruebas> --maxWorkers=2`, `pnpm tsc -b --noEmit`, `pnpm eslint .`, los dos e2e citados
  - Depends on: T0
- [x] T9 — Interfaz: Resumen, mapa, Programar, Ajustes, Historial, Duplicados y Nube (REQ-022, REQ-024, REQ-035, REQ-036, REQ-038, REQ-040, REQ-042, REQ-045, REQ-046, REQ-047, REQ-049, REQ-051, REQ-052)
  - Files or modules: `src/features/{summary,explorer,schedule,settings,history,duplicates,cloud}/**`, `e2e/focus-flows.spec.ts`. De REQ-022, pintar «en curso» o «interrumpida» a partir de `started`; de REQ-052, la altura de `.link-btn` (`summary.css`). No toca `src/ipc/**`
  - Verification: como T8, con `e2e/focus-flows.spec.ts`
  - Depends on: T0
- [x] T10 — Documentos y textos (REQ-053, REQ-055, REQ-056)
  - Files or modules: `docs/guide.*.md`, `docs/privacy.*.md`, `docs/signing.*.md`, `docs/security/**`, `docs/rules/README.md`, `README*.md`, y el texto de claves existentes en `src/i18n/*.json` (`tour.step.clean-bin`, `welcome.never`, `cleanup.elevated.detail`, `schedule.result.movedBytes`); pruebas de `src/features/tour` y `src/i18n`
  - Verification: `node scripts/check-i18n-keys.mjs`; pruebas de la guía y del recorrido en vitest
  - Depends on: T0
- [x] T11 — Costuras, batería completa y medición (REQ-001, REQ-057)
  - Files or modules: lo que los informes pidan entre paquetes; `e2e/installed/audit.mjs`; `CHANGELOG.md` (`## [Unreleased]`)
  - Verification: todos los comandos de `.sdd/project.json`; `node e2e/installed/journey.mjs` y `audit.mjs` sobre `target/release`; contar en esta PC las cachés de herramientas que quedan fuera por `protected_inside`; capturas en claro y oscuro de lo que cambió; en la app compilada, cerrar con y sin limpieza en curso
  - Depends on: T1, T2, T3, T4, T5, T6, T7, T8, T9, T10
- [ ] T12 — Versión 0.9.0 y publicación (REQ-058)
  - Files or modules: manifiestos, `CHANGELOG.md`, `README*.md`; PR, etiqueta `v0.9.0`
  - Verification: `check-exact-versions.mjs`; CI del PR y de `main`; tras publicar, sumas, firmas (`verify-signature.mjs`) y `audit.mjs` sobre la portable descargada
  - Depends on: T11

## Test strategy

- Unit: una prueba por requisito, escrita antes del arreglo y vista fallar; en Rust junto al módulo o en `tests/` del crate, en la interfaz con vitest.
- Integration: `cargo test --workspace`, contrato Rust-TypeScript (`src/ipc/__contract__` y `src-tauri/src/ipc/tests/contract.rs`), `pnpm test:reports`, `pnpm check:scripts`. Un `tasks.json` de la 0.8.1 como fixture para REQ-007 y REQ-012.
- End-to-end or manual: Playwright sobre el simulador (teclado de diálogos, foco, botones); `journey.mjs` y `audit.mjs` sobre la app compilada en el escritorio oculto, en claro y oscuro.
- Sin probar en esta PC, y así se anota: la desinstalación real con borrado de datos (borraría los datos del dueño), la unidad de red caída (REQ-025), y el cierre con una limpieza de administrador real, que pide UAC (REQ-019).
- Security and secret scanning: `cargo deny check`, `check-personal-paths.mjs`, `check-signing-key.mjs`, gitleaks de la CI; revisión final por niveles con `personal-security-reviewer` sobre T1, T2, T4, T5 y T6.

## Migration and compatibility

- `settings.json`: sin cambio de formato; un marcador con problemas deja de invalidar el fichero.
- Reglas: ningún id existente cambia de riesgo ni de método, porque `validate_task` rechaza una tarea con una regla que dejó de ser `seguro` y con ella el fichero entero. Lo recortado va a ids nuevos (`vscode-workspace-storage`, `pnpm-metadata-cache`), los dos `revisar`. Un elemento aprobado que ya no pertenece a su regla deja de limpiarse hasta aprobarse otra vez.
- Tareas programadas: `started` es un valor nuevo en disco que una versión anterior no entiende; no hay vuelta a una versión anterior. Instalada y portable no comparten carpeta de datos.
- Aprobaciones manuales de `pnpm.exe` autónomo: el hash aprobado pasa a incluir `dist`, así que se piden otra vez.
- Firmas de actualización ya publicadas (`file:` sin `version:`): siguen valiendo.
- CLI: `data clear --yes` es nueva; nada existente cambia de forma ni de código de salida.

## Rollback

- Cada paquete va en su commit sobre la rama `audit/0-8-1-review`: se puede revertir uno sin los demás.
- Si la 0.9.0 publicada fallara, la 0.8.1 sigue descargable y el actualizador no baja de versión: se corrige hacia delante con una 0.9.1.

## Risks

- **Varios implementadores en el mismo árbol**: carriles en serie por crate, T0 antes que nadie, y la regla de esperar y repetir ante una compilación rota por un fichero ajeno. Los comandos pesados van de uno en uno con `turnstile.sh`.
- **Catálogos compartidos**: las claves nuevas las pone T0; T8, T9 y T10 solo cambian el texto de claves existentes o añaden alguna con una escritura corta y completa. `check-i18n-keys.mjs` al final de cada paquete.
- **REQ-003 lee fechas del disco al estimar** (el árbol no las guarda): solo primer nivel de `%TEMP%` y, en carpetas, un recorrido que para en el primer fichero reciente; ante error, se conserva.
- **REQ-001 con `protected_inside`**: una caché de herramienta con un `.env.example` dentro dejaría de limpiarse; se mide en T11 sobre las cachés reales de esta PC y, si es frecuente, se vuelve a decidir antes de publicar.
- **El cierre con limpieza** toca el bucle de eventos de la ventana: se prueba en la app compilada, también que cerrar sin limpieza sigue igual.
- **La orden `data clear`** borra datos: solo en la copia instalada, solo con `--yes`, nunca siguiendo enlaces, y con el mismo código ya probado de «Borrar datos locales».
- **La sesión puede cortarse** (ya pasó una vez): cada paquete verificado se guarda con un commit local en la rama.

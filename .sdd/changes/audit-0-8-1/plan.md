# Implementation plan: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Approach

Cada hallazgo ya trae fichero, línea, escenario y arreglo propuesto en `findings/<parte>.md`. El trabajo se reparte en
paquetes **por propiedad de ficheros**, no por tema, para que varios implementadores trabajen a la vez sin pisarse. Cada
arreglo empieza por una prueba que falla con el código de hoy (es además la confirmación del hallazgo) y termina con esa
prueba en verde. Si al escribir la prueba el hallazgo no se reproduce, no se toca el código: se anota en
`verification.md` como descartado con la evidencia.

La sesión principal coordina, hace las costuras entre paquetes (T11), corre la batería completa y publica. Los
implementadores no hacen `git commit`, no cambian `state.json` y no tocan ficheros de otro paquete: si lo necesitan, lo
dicen en su informe.

### Contrato entre paquetes (fijado aquí para que Rust y TypeScript coincidan)

- **Vista previa** (`PreviewSkippedDto.reason`, hoy solo `tool_not_found`): se añaden `excluded_inside` (REQ-001: una
  herramienta alcanzaría algo excluido o protegido) y `missing` (REQ-008: el elemento ya no existe). `tool` va vacío
  cuando no aplica.
- **Actualización** (REQ-029): evento nuevo `update://progress` con `{ phase: 'downloading' | 'installing',
  received: number, total: number | null }`; el primero se emite cuando la confirmación nativa ya se aceptó.
  `install_update` responde `Busy` con una limpieza en curso, y `run_cleanup` responde `Busy` mientras se instala.
- **Tareas** (REQ-022): `TaskOutcome` gana `interrupted`.
- **Discos** (REQ-037): sin cambio de contrato; el reductor compara capacidad y etiqueta.
- **Cierre con limpieza** (REQ-019): todo en Rust (`CloseRequested` + `native_confirm`); la interfaz no cambia.
- **CLI** (REQ-030): orden nueva `spacewise-cli data clear --yes`, que reutiliza «Borrar datos locales».

## Ordered tasks

<!-- One checklist item per task: "- [ ] T<n> — title (REQ-NNN, ...)". Close it with [x]; drop it with
"- [-] T<n> ... dropped: <reason>". Every requirement needs at least one task that is not dropped. -->

- [ ] T1 — Reglas y borrado de temporales (REQ-003, REQ-006, REQ-007, REQ-009, REQ-011, REQ-012)
  - Files or modules: `crates/rules/**`, `docs/rules/**`, `crates/cleaner/src/{walk_delete,recycle,dry_run,engine,command,pnpm_store}.rs` y sus pruebas en `crates/cleaner/tests/`; textos de reglas en `src-tauri/src/rule_texts.rs` y `src/features/rule-texts.ts` si cambia el seed
  - Verification: `cargo test -p spacewise-rules -p spacewise-cleaner`; `node scripts/fixtures/run.mjs`
  - Depends on: none
- [ ] T2 — Duplicados, freno, nube y verificación de herramientas (REQ-002, REQ-004, REQ-005, REQ-010, REQ-013)
  - Files or modules: `crates/cleaner/src/{manual,dupes,unattended,dehydrate,plan}.rs`, `crates/cleaner/src/verify/**`, `crates/cleaner/src/ffi/cfapi.rs` y sus pruebas. De REQ-008, solo la ruta con prefijo en `plan.rs` (`add_file_probing`)
  - Verification: `cargo test -p spacewise-cleaner`
  - Depends on: none
- [ ] T3 — Motor de análisis y registro (REQ-014, REQ-015, REQ-016, REQ-017)
  - Files or modules: `crates/scanner/**`, `crates/diaglog/**`
  - Verification: `cargo test -p spacewise-scanner -p spacewise-diaglog`
  - Depends on: none
- [ ] T4 — CLI y resultados de tareas (REQ-001, REQ-020, REQ-021, REQ-022, REQ-030, REQ-054)
  - Files or modules: `crates/cli/**`, `crates/cleaner/src/scheduled_store.rs`, `crates/cleaner/src/texts/*.json`. De REQ-001, la parte del CLI (`plan.rs`); de REQ-030, la orden `data clear`
  - Verification: `cargo test -p spacewise-cli -p spacewise-cleaner scheduled`
  - Depends on: none
- [ ] T5 — Comandos de la app, ajustes y cierre (REQ-001, REQ-008, REQ-019, REQ-023, REQ-024, REQ-025, REQ-026, REQ-027)
  - Files or modules: `src-tauri/src/ipc/**` (menos `tests.rs` ajenos), `src-tauri/src/{settings,window,data_dir,state,native_confirm,cleanup}.rs`. De REQ-001 y REQ-008, la vista previa de la app; de REQ-024 y REQ-025, el lado Rust
  - Verification: `cargo test -p spacewise-app`
  - Depends on: none
- [ ] T6 — Actualización, portable y tareas de otra copia (REQ-018, REQ-028, REQ-029, REQ-033)
  - Files or modules: `src-tauri/src/{updater,updater_ipc,portable_update,scheduled_ipc,main}.rs`, `crates/scheduler/**`. De REQ-029, el lado Rust salvo el rechazo en `run_cleanup`, que va en T11
  - Verification: `cargo test -p spacewise-app updater portable scheduled`; `cargo test -p spacewise-scheduler`
  - Depends on: none
- [ ] T7 — Instalador, comprobaciones y servicio de informes (REQ-030, REQ-031, REQ-032, REQ-053)
  - Files or modules: `src-tauri/nsis/**`, `scripts/**` (menos `known-tools`), `services/reports/**`. De REQ-053, solo la prueba del nombre del instalador
  - Verification: `pnpm check:scripts`; `pnpm test:reports`
  - Depends on: T4 (la orden `data clear`)
- [ ] T8 — Interfaz: Limpieza, actualización, armazón, diálogos y estilos (REQ-029, REQ-034, REQ-037, REQ-039, REQ-041, REQ-043, REQ-044, REQ-045, REQ-048, REQ-052, REQ-001, REQ-008, REQ-025)
  - Files or modules: `src/features/{cleanup,update,crash}/**`, `src/app/**`, `src/components/**`, `src/styles/**`, `src/ipc/**` (tipos, simulador y contrato de lo fijado arriba), `e2e/dialog-keys.spec.ts` y `e2e/buttons.spec.ts`. De REQ-045, «Quitar» en `ReviewScreen`; de REQ-001 y REQ-008, pintar los motivos nuevos; de REQ-025, no releer discos con una lectura en curso
  - Verification: `pnpm vitest run --maxWorkers=2`, `pnpm tsc -b --noEmit`, `pnpm eslint .`, los dos e2e citados
  - Depends on: none
- [ ] T9 — Interfaz: Resumen, mapa, Programar, Ajustes, Historial, Duplicados, Nube y Ayuda (REQ-022, REQ-024, REQ-035, REQ-036, REQ-038, REQ-040, REQ-042, REQ-045, REQ-046, REQ-047, REQ-049, REQ-050, REQ-051)
  - Files or modules: `src/features/{summary,explorer,schedule,settings,history,duplicates,cloud,help}/**`, `e2e/focus-flows.spec.ts`. De REQ-022, mostrar `interrupted` en el último resultado. No toca `src/ipc/**`
  - Verification: como T8, con `e2e/focus-flows.spec.ts`
  - Depends on: none
- [ ] T10 — Documentos y textos (REQ-053, REQ-055, REQ-056)
  - Files or modules: `docs/guide.*.md`, `docs/privacy.*.md`, `docs/signing.*.md`, `docs/security/**`, `docs/rules/README.md`, `README*.md`, y el texto de claves existentes en `src/i18n/*.json` (`tour.step.clean-bin`, `welcome.never`, `cleanup.elevated.detail`, `schedule.result.movedBytes`); pruebas de `src/features/tour` y `src/i18n`
  - Verification: `node scripts/check-i18n-keys.mjs`; pruebas de la guía y del recorrido en vitest
  - Depends on: none
- [ ] T11 — Costuras, batería completa y medición (REQ-001, REQ-029, REQ-057)
  - Files or modules: lo que quede entre paquetes (rechazo `Busy` de `run_cleanup` mientras se instala; coherencia del contrato Rust y TypeScript); `e2e/installed/audit.mjs`
  - Verification: todos los comandos de `.sdd/project.json`; `node e2e/installed/journey.mjs` y `audit.mjs` sobre `target/release`; capturas en claro y oscuro de lo que cambió
  - Depends on: T1, T2, T3, T4, T5, T6, T7, T8, T9, T10
- [ ] T12 — Versión 0.9.0 y publicación (REQ-058)
  - Files or modules: manifiestos, `CHANGELOG.md`, `README*.md`, guías si cambian pantallas; PR, etiqueta `v0.9.0`
  - Verification: `check-exact-versions.mjs`; CI del PR y de `main`; tras publicar, sumas, firmas (`verify-signature.mjs`) y `audit.mjs` sobre la portable descargada
  - Depends on: T11

## Test strategy

- Unit: una prueba por requisito, escrita antes del arreglo y vista fallar; en Rust junto al módulo o en `tests/` del crate, en la interfaz con vitest.
- Integration: `cargo test --workspace`, contrato Rust-TypeScript de `src/ipc/__contract__`, `pnpm test:reports`, `pnpm check:scripts`.
- End-to-end or manual: Playwright sobre el simulador (teclado de diálogos, foco, botones); `journey.mjs` y `audit.mjs` sobre la app compilada en el escritorio oculto, en claro y oscuro. No se ejecuta el desinstalador en esta PC.
- Security and secret scanning: `cargo deny check`, `check-personal-paths.mjs`, `check-signing-key.mjs`, gitleaks de la CI; revisión final por niveles con `personal-security-reviewer` sobre T1, T2, T5 y T6.

## Migration and compatibility

- `settings.json`: sin cambio de formato; un marcador a una carpeta ausente deja de invalidar el fichero.
- Tareas programadas: `interrupted` es un valor nuevo de resultado; una versión anterior que lo lea lo trata como desconocido. El resultado provisional lo sustituye siempre el final.
- Firmas de actualización ya publicadas (`file:` sin `version:`): siguen valiendo.
- Reglas: `pnpm-cache` pasa a borrarse como carpeta; `workspaceStorage` cambia de riesgo. Una tarea programada que tuviera aprobada una regla cambiada pide aprobarse de nuevo, como ya pasa cuando cambia una regla.
- CLI: `data clear --yes` es nueva; nada existente cambia de forma ni de código de salida.

## Rollback

- Cada paquete va en su commit sobre la rama `audit/0-8-1-review`: se puede revertir uno sin los demás.
- Si la 0.9.0 publicada fallara, la 0.8.1 sigue descargable y el actualizador no baja de versión: se corrige hacia delante con una 0.9.1.

## Risks

- **Muchos paquetes a la vez en una PC cargada**: los comandos pesados van de uno en uno con `turnstile.sh`; los implementadores salen en dos tandas según RAM y CPU.
- **Catálogos compartidos**: T8, T9 y T10 añaden o cambian claves en los mismos cinco ficheros; cada cambio se hace con una escritura corta y completa (un guion de Node por clave nueva), nunca dejando el fichero a medias, y `check-i18n-keys.mjs` se corre al final de cada paquete.
- **Cambios de reglas sin la app delante** (Teams, VS Code): siempre hacia borrar menos.
- **El cierre con limpieza** toca el bucle de eventos de la ventana: se prueba en la app compilada, también que cerrar sin limpieza sigue igual.
- **La sesión puede cortarse** (ya pasó una vez): cada paquete verificado se guarda con un commit local en la rama.

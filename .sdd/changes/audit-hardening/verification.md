# Verification: Close the findings of the 0.5.3 audit (security, robustness, usability)

## Environment

- Revision: `92f583d` (rama `audit-hardening`) más el árbol de trabajo sin commit, 2026-12-19.
- Relevant runtime and tool versions: Windows 11 26200, Rust estable del proyecto, Node 24, pnpm 11.17.0.

## Evidence

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | `node scripts/check-signing-key.mjs` y sus 13 pruebas; firmador de tauri-cli 2.13.0 probado en Linux aislado; `verify-signature.mjs` contra el zip publicado de la 0.5.3 | pass | Local en verde. El flujo `release.yml` nuevo no ha corrido en GitHub: hace falta un push y una etiqueta |
| REQ-002 | `cargo test -p spacewise-helper -p spacewise-cleaner --lib`; pruebas del menú en `summary.test.tsx` | pass | `judge_helper`, `closed_folder`, opción apagada con su motivo |
| REQ-003 | `cargo test -p spacewise-app portable_update` | pass | 12 pruebas |
| REQ-004 | `cargo test -p spacewise-app scheduled`; `schedule.test.tsx` | pass | 27 pruebas; cancelar la ventana no guarda nada |
| REQ-005 | `cargo test -p spacewise-app the_page_cannot` | pass | 1 prueba |
| REQ-006 | `node scripts/check-workflows.mjs` | skip | `weekly.yml` escrito y con acciones fijadas; solo se prueba de verdad en GitHub tras un push |
| REQ-007 | `cargo test -p spacewise-app settings` | pass | 33 pruebas |
| REQ-008 | `cargo test -p spacewise-scanner disk_fault`; `a_drive_that_goes_away…`; `summary.test.tsx`, `history.test.tsx` | pass | Motor e interfaz |
| REQ-009 | `cargo test -p spacewise-scanner --test handles` | pass | 3 pasadas seguidas; no se comprobó contra una fuga provocada |
| REQ-010 | `cargo test -p spacewise-scanner --test mutations --test load_limits` | pass | Unas 8.000 alteraciones sin pánico; 1.040 cabeceras falsas reservan 1 MB como mucho |
| REQ-011 | `node e2e/installed/journey.mjs` sobre la app compilada, en esta PC | pass | 11 pasos en verde, con la bienvenida del primer arranque. `journey.yml` no ha corrido en GitHub. La pausa de la primera animación (85 a 117 ms) no es del código: el perfil da menos de 15 ms de JavaScript; sale igual en la 0.5.3 |
| REQ-012 | `pnpm playwright test e2e/layout.spec.ts` | pass | 960x640, 1000x700 y 1280x800 |
| REQ-013 | `summary.test.tsx` (bienvenida del primer arranque); `the_welcome_is_only_for_a_data_folder_never_used` | pass | Maqueta aprobada por el dueño el 2026-12-19; sale una vez y no a quien ya usaba la app |
| REQ-014 | `AboutScreen.test.tsx`; `summary.test.tsx` (enlace «Saber más»); títulos de la guía | pass | Propuesta aprobada por el dueño el 2026-12-20: guía desde Acerca de y enlace junto a la diferencia con Windows, en Resumen y en el mapa |
| REQ-015 | `cleanup-flow.test.tsx`, `DuplicatesScreen.test.tsx` | pass | Textos nuevos en los dos idiomas |
| REQ-016 | Pruebas de `src/i18n`; `node scripts/check-i18n-keys.mjs`; `node scripts/fixtures/run.mjs` | pass | 1024 claves en paridad, 29 ejemplos |
| REQ-017 | Lectura de los documentos; `node scripts/check-personal-paths.mjs`; `pnpm screenshot` | pass | Documentos al día en los dos idiomas y capturas regeneradas el 2026-12-20 |
| REQ-018 | `personal-harness sdd check` | pass | Solo lista `audit-hardening`; los de la 0.3 y la 0.4 se cerraron con la aprobación del dueño |

## Commands

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| test | `cargo test --workspace`; `pnpm vitest run --maxWorkers=2` y `pnpm test:reports` | pass | 67 grupos en verde, 0 fallos; 45 ficheros, 794 pruebas; informes con salida 0 |
| e2e | `pnpm playwright test --workers=1` | pass | 42 recorridos |
| lint | `cargo clippy --workspace --all-targets -- -D warnings -D clippy::unwrap_used -D clippy::expect_used`; `pnpm eslint . --max-warnings 0` | pass | Sin avisos; Sin avisos |
| format | `cargo fmt --all -- --check`; `pnpm prettier --check .` | pass | Limpios |
| typecheck | `pnpm tsc -b --noEmit` | pass | Sin errores |
| scripts | `pnpm check:scripts` | pass | Salida 0 |
| build | `cargo build --workspace && pnpm vite build` | pass | Salida 0 |
| package | — | skip | Los instaladores se hacen al publicar, que decide el dueño |
| supply-chain | `node scripts/check-exact-versions.mjs && node scripts/check-i18n-keys.mjs && node scripts/check-personal-paths.mjs && cargo deny check` | pass | advisories, bans, licenses y sources ok; el cambio no añade dependencias |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes.
- [x] No unrelated changes are present.

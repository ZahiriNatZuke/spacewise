# Verification: In-app help, guided tour and three more languages (0.7.0)

## Environment

- Revision: árbol de trabajo sobre `17c150d`, 2026-12-20
- Relevant runtime and tool versions: Windows 11 26200, Node y pnpm 11.17.0 del proyecto, Rust de `rust-toolchain.toml`

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | `?` y F1 abren la ayuda por el tema de la pantalla | pass | `e2e/help.spec.ts` (F1, foco y Escape); app compilada con `e2e/installed/v07.mjs` |
| REQ-002 | Guía completa, enlaces con destino y buscador | pass | `src/features/help/guide.test.ts` (estructura igual y enlaces en los cinco idiomas); `e2e/help.spec.ts` cada tema en cada tamaño |
| REQ-003 | Bienvenida, Acerca de y «Saber más» abren el panel, no GitHub | pass | `summary.test.tsx`, `AboutScreen.test.tsx`: ninguna llamada a `open_link` |
| REQ-004 | Recorrido según el guion, sin tocar el motor ni el perfil | pass | `script.test.ts` (código igual al guion); `e2e/tour.spec.ts` con clics reales; 33 pasos en la app compilada con ajustes y `localStorage` idénticos |
| REQ-005 | Teclado, axe y animaciones | pass | `e2e/tour.spec.ts`: recorrido entero solo con teclado, axe en claro y oscuro; `e2e/help.spec.ts` |
| REQ-006 | Interfaz completa en pt, fr e it | pass | `scripts/check-i18n-keys.mjs`: 1151 claves en 5 idiomas, mismos parámetros, nada en inglés; cambio de idioma en la app compilada |
| REQ-007 | Ventanas nativas, avisos, motivos y reglas | pass | Pruebas de `texts.rs`, `rule_texts.rs`, `reason.rs`, `notify.rs` y `unattended.rs` en los cinco idiomas |
| REQ-008 | Revisión de cada idioma por otra persona | pass | Tres revisiones independientes (2026-12-20): pt 56 correcciones, it 65, fr unas 45; ningún error de borrar o recuperar; ver `review.md` |
| REQ-009 | Tamaño, sitio y memoria de la ventana | pass | Pruebas de `placement.rs`; `e2e/installed/v07-window.mjs` en la app compilada: abre centrada, recuerda normal y maximizada, olvida al borrar los datos |
| REQ-010 | Nada cortado desde 683x384 | pass | `e2e/small-window.spec.ts`: cinco idiomas por tres tamaños |
| REQ-011 | 0.7.0 en todos los sitios | pass | `scripts/check-exact-versions.mjs`, que ahora lo exige; capturas renovadas |
| REQ-012 | Foco y mensaje en su sitio en cada paso | pass | `e2e/tour.spec.ts`: 33 pasos por ocho tamaños en los cinco idiomas |

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| test | `cargo test --workspace`; `pnpm vitest run --maxWorkers=2`; `pnpm test:reports` | pass | 1196 de Rust, 830 de interfaz, 81 de informes |
| e2e | `pnpm playwright test` (3 procesos) | pass | 85 de 85, en dos mitades |
| build | `pnpm tauri build --no-bundle` | pass | App 0.7.0 abierta y probada en un escritorio oculto |
| package | no se ejecutó | skip | El instalador firmado lo hace la publicación en GitHub; aquí se compiló y probó la app sin empaquetar |
| lint | `cargo clippy --workspace --all-targets -- -D warnings`; `pnpm eslint . --max-warnings 0` | pass | Sin avisos |
| format | `cargo fmt --all -- --check`; `pnpm prettier --check .` | pass | |
| typecheck | `pnpm tsc -b --noEmit` | pass | |
| supply-chain | versiones, claves, rutas personales y `cargo deny check` | pass | driver.js 1.14.0 exacta, Socket sobre 0,7 |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes.
- [x] No unrelated changes are present.

## Deviations and residual risk

- Los nombres de Windows y de Google Drive en pt, fr e it salen de la documentación o de webs, no de un Windows en ese idioma:
  SmartScreen, aviso de administrador, Liberador de espacio. Un nombre distinto se entiende igual; no cambia qué se borra.
- No se probó con dos pantallas reales de distinta escala: el mínimo lógico y la pantalla de la ventana maximizada tienen
  prueba de cálculo, no de equipo.
- El instalador sigue solo en inglés (ver plan).
- Narrador y Windows 10: pendientes de prueba manual, como en la 0.6.

# Verification: Spacewise 0.4.1: comandos claros y cifras honestas en las guías

## Environment

- Revision: base 29ddfe4 (0.4.0) más los cambios de la rama de 0.4.1.
- Relevant runtime and tool versions: rustc 1.100.1, Node 24.18.0, pnpm del `packageManager`, Windows 11 LTSC 2024
  (10.0.26200), WebView2 del sistema.

## Evidence

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Seed: cada `command` analizado con el parser real de PowerShell | pass | 20 líneas sin errores; `crates/rules/tests/seed.rs` |
| REQ-002 | Pruebas del seed: `guide_only` con `command`, pasos o enlace | pass | `crates/rules/tests/seed.rs`, `policy.rs` |
| REQ-003 | Pasos a mano sin «Copiar», en el idioma de la app | pass | `cleanup-flow.test.tsx`, `manual.test.tsx` |
| REQ-004 | `manual_line` pegable: NuGet, pip (`-I -m pip`), `@` | pass | `crates/cleaner/tests/command.rs`, `ps_tests` |
| REQ-005 | Detalles de lo que corre la app sin «Copiar» | pass | `cleanup-flow.test.tsx` |
| REQ-006 | Cifra de lo que libera la app aparte de lo manual | pass | `cleanup-flow.test.tsx` (pantalla de elegir) |
| REQ-007 | Playwright: navegadores y perfiles del MCP separados | pass | `crates/rules/tests/candidates.rs` |
| REQ-008 | Hugging Face fila por modelo | pass | `crates/rules/tests/candidates.rs` |
| REQ-009 | Toolbox solo copias y descargas | pass | `crates/rules/tests/candidates.rs` |
| REQ-010 | Resto de guías del seed | pass | `crates/rules/tests/seed.rs`, parser de PowerShell |
| REQ-011 | Herramientas comprobadas en la pantalla de elegir | pass | `cleanup-flow.test.tsx`; recorrido real paso 5 (uv pedía permiso, aprobado en el diálogo nativo; pnpm «no está instalado», fuera de la cifra) |
| REQ-012 | Candado de uv y Detener | pass | `crates/cleaner/tests/command.rs` (candado, candado breve, candado conseguido y trabajo, Detener); recorrido real: Detener en 200–315 ms sin `uv cache prune` vivo; candado real cortado a los 11 s con motivo |
| REQ-013 | Lista en vivo y cifras medidas | pass | `cleanup-flow.test.tsx`; recorrido real: «Este paso lleva N s», cifra medida «40 MB… Lo limpió uv» |
| REQ-014 | Papelera que no cabe o purga | pass | `cleanup-flow.test.tsx` (no cabe, purga, desbordado en el resultado); `gain.rs` |
| REQ-015 | Vaciado visible | pass | `cleanup-flow.test.tsx`; recorrido real paso 10 (captura `10-vaciando.png`, cancelado en Windows) |
| REQ-016 | Botón del aviso desactivado sin la casilla | pass | Recorrido real paso 9: `Borrar definitivamente=False` por UI Automation |
| REQ-017 | El resultado nombra el disco | pass | `cleanup-flow.test.tsx`; recorrido real («Limpieza de Data (D:)») |
| REQ-018 | Cambio de disco conserva vista y análisis | pass | `navigation.test.tsx`; recorrido real paso 3 (D: sigue y termina tras ir a C: y volver) |
| REQ-019 | Google Drive y extraíbles | pass | `cloud*.test.tsx`, `crates/scanner/src/volumes.rs` tests; recorrido real (nube) |
| REQ-020 | Explorar: pequeños relativos a la carpeta | pass | `crates/scanner/tests/tree_model.rs`, `explorer` tests |
| REQ-021 | Diseño y barra de título | pass | Pruebas de tokens y `titlebar.test.tsx`; recorrido real: doble clic maximiza y restaura, menú del sistema con Restaurar, Mover, Tamaño, Minimizar, Maximizar y Cerrar |
| REQ-022 | Textos | pass | `check-i18n-keys` (933 claves en paridad) y pruebas de pantallas |
| REQ-023 | Comillas que no se cierran antes de tiempo | pass | `ps_tests::a_pasted_word_never_ends_its_quotes_early`; parser real de PowerShell (1 sentencia) |

## Commands

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| build | `cargo build --workspace` y `vite build` (dentro de `pnpm tauri build --no-bundle`) | pass | Compilación release de 0.4.1 sin avisos |
| test | `cargo test --workspace` y `vitest run --maxWorkers=2` | pass | Workspace 3 vueltas seguidas sin fallos; app 291/291; vitest completo en verde |
| lint | `cargo clippy --workspace --all-targets -- -D warnings`, `eslint . --max-warnings 0` | pass | rc 0 |
| format | `cargo fmt --check`, `prettier --check .` | pass | rc 0 |
| typecheck | `tsc -b --noEmit` | pass | rc 0 |
| supply-chain | `check-exact-versions`, `check-i18n-keys`, `check-personal-paths`, `cargo deny check` (y el resto de `check:scripts`, `check-unsafe` incluido) | pass | rc 0 |
| e2e | `playwright test --workers=1` | pass | 18/18; la prueba de «Añadir a la limpieza» se puso al día: una herramienta de versión desconocida pide permiso antes de marcarse |
| package | `pnpm tauri build --no-bundle` | pass | `target/release/spacewise.exe` 0.4.1; el instalador firmado lo hace la CI de release |
| recorrido real | `node e2e/installed/journey-041.mjs --drive=D --uv-python=<python>` | pass | 13/13 pasos tras los arreglos de la revisión, con el menú del sistema medido en el punto del clic; `target/installed-journey-041/report.json` y capturas |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes (`check-personal-paths`, `personal-security-check`).
- [x] No unrelated changes are present.

## Deviations and residual risk

- Pruebas inestables encontradas y arregladas: las pruebas generales usaban el mutex de limpieza real del usuario
  (choque entre pruebas paralelas o con la app abierta). Ahora cada una tiene el suyo. Dos pruebas de borrado aceptan
  hasta 2 s de «borrado pendiente» si el antivirus tiene abierto el fichero; siguen fallando si algo lo vuelve a escribir.
- USB físico en FAT/exFAT: cubierto por pruebas de unidad y la revisión de seguridad; sin dispositivo conectado no se
  probó en la app real.
- Snap Layouts al pasar por el botón de maximizar no se implementa (limitación de una barra de título propia).

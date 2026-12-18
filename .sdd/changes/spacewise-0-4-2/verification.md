# Verification: Spacewise 0.4.2

## Environment

- Revision: base 2e20133 (0.4.1) más los cambios de la rama `release/0.4.2`.
- Relevant runtime and tool versions: rustc 1.100.1, Node 24.18.0, pnpm del `packageManager`, Windows 11 LTSC 2024
  (10.0.26200), WebView2 del sistema.

## Evidence

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Vista en vivo entre la barra y «Detener» | pass | `cleanup-flow.test.tsx`, `crates/cleaner/tests/command.rs`; recorrido real con uv |
| REQ-002 | Sin vista si solo va a la Papelera | pass | `cleanup-flow.test.tsx` |
| REQ-003 | Herramienta en silencio: lo dice, con tiempo y espacio | pass | `cleanup-flow.test.tsx` |
| REQ-004 | Barra de «Vaciando la Papelera» alineada | pass | `cleanup-flow.test.tsx`; captura del recorrido real |
| REQ-005 | Parada a medias: dice lo liberado | pass | `cleanup-flow.test.tsx`, pruebas de `ipc/tests/clean` |
| REQ-006 | Aviso de uv | pass | `cleanup-flow.test.tsx`; recorrido real |
| REQ-007 | Límite por inactividad | pass | `crates/cleaner/tests/command.rs` |
| REQ-008 | Salida tratada como texto no fiable | pass | `crates/cleaner/src/live.rs`, `cleanup-flow.test.tsx` |
| REQ-009 | Cada disco conserva su análisis | pass | `drive-switch.test.tsx`, `ipc/tests/saved.rs`; recorrido real alternando D: y C: |
| REQ-010 | Alternar en Limpieza sin error ni salto | pass | `drive-switch.test.tsx`, e2e `wide`; recorrido real |
| REQ-011 | Colores en la barra lateral | pass | `drive-switch.test.tsx`; recorrido real |
| REQ-012 | Ancho completo a 2560 px en todas las pantallas | pass | e2e `wide` |
| REQ-013 | Desplegar no mueve columnas | pass | e2e `wide` a 1500, 1920 y 2560 px; ninguna hoja de estilos puede usar columnas automáticas (`tokens-only.test.ts`) |
| REQ-014 | Lista bloqueada y con carga al prepararse | pass | `cleanup-flow.test.tsx` |
| REQ-015 | Se ve la comprobación tras dar permiso | pass | `cleanup-flow.test.tsx` |
| REQ-016 | Cargador de la marca y barra viva | pass | `StateMessage.test.tsx`, `cleanup-flow.test.tsx`; capturas con y sin «reducir animaciones» |
| REQ-017 | Mismo aire en el formulario de programar | pass | e2e `wide` a 1000, 1280, 1600 y 2560 px, alternando todas las opciones |
| REQ-018 | Selector de hora | pass | `TimeField.test.tsx`, `schedule.test.tsx` |
| REQ-019 | Ajustes en una pantalla | pass | `SettingsScreen.test.tsx`, e2e `wide` |
| REQ-020 | Historial con gráficos | pass | `history.test.tsx`, e2e `wide`; capturas a 1100 y 2560 px |
| REQ-021 | Nombres sin análisis abierto | pass | `ipc/tests/clean/history.rs`, `history.test.tsx` |
| REQ-022 | La otra columna del Historial no se mueve | pass | e2e `wide` |
| REQ-023 | Explorar no falla si otro disco se abre por detrás | pass | `drive-switch.test.tsx` |

## Commands

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| build | `cargo build --workspace` y `vite build` (dentro de `pnpm tauri build --no-bundle`) | pass | Compilación release de 0.4.2 |
| package | `pnpm tauri build --no-bundle` | pass | `target/release/spacewise.exe` 0.4.2; el instalador firmado lo hace la CI de release |
| test | `cargo test --workspace` (en dos partes) y `vitest run --maxWorkers=2` | pass | Rust 1107/1107; vitest 702/702 |
| e2e | `playwright test` | pass | 31/31 con tres procesos; después, `wide.spec.ts` 15/15 con las dos pruebas de la segunda revisión |
| lint | `cargo clippy --workspace --all-targets -- -D warnings`, `eslint . --max-warnings 0` | pass | rc 0 |
| format | `cargo fmt --all -- --check`, `prettier --check .` | pass | rc 0 |
| typecheck | `tsc -b --noEmit` | pass | rc 0 |
| supply-chain | `check-exact-versions`, `check-i18n-keys`, `check-personal-paths`, `cargo deny check` | pass | rc 0; sin dependencias nuevas |
| recorrido real | `node e2e/installed/journey-041.mjs --drive=D --uv-python=<python>` | pass | 14/14: alternar D: y C: en 16–217 ms, 612 MB con los dos análisis |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes (`check-personal-paths`, `personal-security-check`).
- [x] No unrelated changes are present.

## Deviations and residual risk

- El recorrido dejaba abierto el menú de sistema de la ventana, que bloquea la app mientras está abierto, y el paso siguiente
  agotaba su tiempo. Era de la prueba: ahora lo cierra y comprueba que la app contesta.
- Los análisis apartados ocupan como mucho 768 MB; uno más grande se vuelve a abrir desde el disco.
- Las limpiezas anteriores a la 0.4.1 no guardaron lo medido: en el Historial siguen con el tamaño previo.

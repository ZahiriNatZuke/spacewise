# Verification: Spacewise: analizador y limpiador de disco para Windows

## Environment

- Revision: `2c79b7a` (rama `feat/scaffold`), 2026-12-03
- Relevant runtime and tool versions: Windows 11 Enterprise LTSC 10.0.26200; rustc 1.100.1 (2026-11-25); Node v24.18.0; pnpm 11.17.0; WebView2 Runtime 158.0.4370.45

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Test de unidad extraíble sin casilla ni botón + e2e instalada v2 prueba 4 (Discos) | pass | `CleanupView.test.tsx` «en una unidad extraíble no hay casilla ni botón de limpiar (REQ-001)»; e2e v2 final (`2c79b7a`): discos con orden, nombres y tamaños correctos (13 de 13 PASA); `final-checks.mjs` REQ-011: C: 302,0 GB, D: 696,3 GB y G: 155,3 GB. La memoria USB real: skip, requiere hardware/admin/reinicio; prueba manual del usuario (sección C) |
| REQ-002 | Tests del recorrido desde la raíz, solo metadatos | pass | `crates/scanner/tests/walk_access.rs`, `walk_review.rs`, `walk_limits.rs`, `tree_from_scan.rs`; bench C: 6,98 M entradas y D: 1,3 M entradas (sección «Puerta de rendimiento (T9)») |
| REQ-003 | Tests de reparse points (junction, symlink, punto de montaje) | pass | `crates/scanner/tests/walk_reparse.rs`; `crates/scanner/src/reparse.rs` |
| REQ-004 | Tests de carpeta sin permiso + bench real | pass | `crates/scanner/tests/walk_access.rs`; bench C: 143 denegados y D: 8 sin abortar (T9, T39) |
| REQ-005 | Tests de progreso parcial y cancelación en Rust y UI; e2e instalada v2 pruebas 2 y 3 | pass | Tests: `crates/scanner/tests/walk_progress.rs`, `summary.test.tsx`, `e2e/scan-progress.spec.ts`. App instalada: `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`): escaneo de C: en 38 s, de D: en 3 s, cancelar en 109 ms. Hay una parada de unos 22 a 26 s en la fase final de cálculo de lo liberable (I1 de la revisión de conformidad): el reloj sigue avanzando y la pantalla dice «Calculando lo que se puede liberar…»; se cumple por los contadores y la pantalla, el porcentaje no avanza en esa fase |
| REQ-006 | Tests de la estrategia de recorrido según `IncursSeekPenalty` | pass | `crates/scanner/src/strategy.rs` y `crates/scanner/tests/walk_progress.rs`; el modo HDD no se probó en un disco giratorio real (la máquina de referencia es SSD) |
| REQ-007 | Tests de tamaño lógico y en disco, y del selector de modo | pass | `crates/scanner/tests/sizing_basic.rs`; `SettingsScreen.test.tsx` (tamaño en disco/lógico en el estado compartido); e2e v2 prueba 10 |
| REQ-008 | Tests de hardlinks contados una sola vez | pass | `crates/scanner/tests/sizing_hardlinks.rs` |
| REQ-009 | Tests de archivos NTFS comprimidos y dispersos | pass | `crates/scanner/tests/sizing_compressed.rs` |
| REQ-010 | Tests de archivos de nube sin copia local; OneDrive real | skip | necesita una cuenta de OneDrive real con ficheros solo en la nube (datos del usuario); prueba manual del usuario (OneDrive «solo en línea», sección C). Cubierto por tests: `crates/scanner/tests/sizing_basic.rs`, `crates/cleaner/tests/decide.rs`, `recycle.rs` |
| REQ-011 | Tests de suma de categorías + libre = capacidad | pass | Tests: `crates/scanner/tests/tree_model.rs`, `summary.test.tsx`. App instalada: `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`): Resumen con 27 casillas en D:, la barra cuadra con la suma. `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-011): C: 302,0 GB, D: 696,3 GB y G: 155,3 GB |
| REQ-012 | Tests del umbral relativo de «otros» | pass | `crates/scanner/tests/tree_model.rs`, `crates/scanner/src/prune.rs`; `summary.test.tsx` (umbral relativo); spec y `design/dataviz.md` actualizados |
| REQ-013 | Tests del máximo de 40 hijos y nodo «otros» | pass | `crates/scanner/tests/tree_model.rs`, `src-tauri/src/ipc/read.rs`, `e2e/perf.spec.ts` (40 hijos, 4 niveles) |
| REQ-014 | Tests de la barra por categorías, leyenda y tabla | pass | `summary.test.tsx` (un segmento y una entrada por categoría no vacía), `crates/scanner/src/categorize.rs`, `e2e/scan-progress.spec.ts`; comparación con maqueta: e2e v2 final (`2c79b7a`, 13 de 13 PASA: Explorar, Resumen y limpieza real de la caché de npm de 8,3 GB, en el historial) |
| REQ-015 | Tests de recomendaciones ordenadas por espacio recuperable | pass | `crates/rules/tests/candidates.rs`, `summary.test.tsx` (6 recomendaciones del simulador en orden) |
| REQ-016 | e2e del explorador contra el simulador: tres niveles, migas, Backspace, tooltip | pass | `Explorer.test.tsx` (7/7), `e2e/journey.spec.ts`, `e2e/keyboard.spec.ts` (T30, T34). Sobre la app real con datos reales: e2e v2 final (`2c79b7a`, 13 de 13 PASA: Explorar, Resumen y limpieza real de la caché de npm de 8,3 GB, en el historial) |
| REQ-017 | axe en es/en y claro/oscuro; tema forzable | pass | `e2e/a11y.spec.ts`: cuatro pasadas, cero violaciones (T34); tests del tema (por defecto, forzado, vuelve atrás) y 5 de Rust (migración 3 a 4); e2e v2 prueba 10: Claro `rgb(233,236,234)`, Oscuro `rgb(18,22,23)`, Sistema sigue a Windows |
| REQ-018 | Tests de zonas protegidas visibles y medidas como el resto | pass | `crates/rules/tests/protected_seed.rs`, `src-tauri/src/ipc/zones.rs`, `Explorer.test.tsx` (nodo protegido con candado y sin acciones) |
| REQ-019 | Tests del seed de 47 reglas y esquema en compilación | pass | `crates/rules/tests/seed.rs`, `crates/rules/build.rs` |
| REQ-020 | Tests de resolución de variables y marcadores | pass | `crates/rules/tests/resolve.rs`, `candidates.rs`, `CleanupView.test.tsx` «carpetas que faltan (REQ-020)»; hallazgos 10 y 11 de T39. El diálogo nativo de carpeta y la clave de Steam reales no tienen prueba automática |
| REQ-021 | Tests del espacio realmente liberable | pass | `crates/rules/tests/candidates.rs`, `crates/rules/src/estimate.rs`. Con la app instalada: e2e v2 final (`2c79b7a`, `run-v2.mjs` prueba 8: 8,3 GB liberados de la caché de npm) |
| REQ-022 | Tests de reglas accionables, informativas y de guía | pass | `crates/rules/tests/policy.rs`, `CleanupView.test.tsx` «las informativas y las de guía no tienen casilla ni botón de ejecutar (REQ-022)» |
| REQ-023 | Tests de preselección solo de `seguro` | pass | `CleanupView.test.tsx` «solo preselecciona los seguro (REQ-023)», `crates/rules/tests/policy.rs`, `crates/cli/src/plan.rs` |
| REQ-024 | Tests de la lista cerrada de herramientas permitidas | pass | `crates/cleaner/tests/command.rs`, `decide.rs`, `verify.rs`, `src-tauri/src/cleanup.rs` |
| REQ-025 | Tests de reglas de proyectos y manifiesto | pass | `crates/rules/tests/candidates.rs`, `crates/rules/src/manifest.rs`; detección ampliada en hallazgo 10 de T39 |
| REQ-026 | Tests de vista previa obligatoria y confirmación | pass | `CleanupView.test.tsx` y `ReviewScreen.test.tsx` (`run_cleanup` no se llama hasta continuar), `crates/cleaner/tests/decide.rs`, `plan.rs`, `e2e/journey.spec.ts` |
| REQ-027 | Tests de dry-run con el mismo informe que la limpieza real | pass | `crates/cleaner/tests/plan.rs`, `revalidate.rs`; `CleanupView.test.tsx` (dry-run); `e2e/journey.spec.ts` (simulación sin tocar nada) |
| REQ-028 | Tests de envío a la Papelera y `NotRecycled`; Papelera real | skip | Papelera real en la app instalada: `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`) (Papelera en simulación, sin borrar nada). La cuota de la Papelera con un VHD requiere administrador; prueba manual del usuario. Tests: `crates/cleaner/tests/recycle.rs`, `decide.rs` |
| REQ-029 | Tests de «movido a la Papelera» frente a «liberado» y vaciar | pass | `CleanupView.test.tsx` (`contents_moved_to_recycle_bin`, vaciar la Papelera con confirmación), `crates/cleaner/tests/plan.rs`. Con la app real: e2e v2 final (`2c79b7a`, 13 de 13 PASA: Explorar, Resumen y limpieza real de la caché de npm de 8,3 GB, en el historial) |
| REQ-030 | Tests de la lista protegida compilada | pass | `crates/rules/tests/protected_seed.rs`, `crates/cleaner/tests/protected_inside.rs`, `recycle.rs`, `decide.rs` |
| REQ-031 | Tests de ruta final desde un handle abierto antes de borrar | pass | `crates/cleaner/tests/revalidate.rs`, `delete.rs`, `recycle.rs` |
| REQ-032 | Tests de junction y symlink: se borra el enlace, no el destino | pass | `crates/cleaner/tests/delete.rs`, `revalidate.rs`, `decide.rs` |
| REQ-033 | Tests de archivos de nube y carpetas con nube: no se tocan | pass | `crates/cleaner/tests/decide.rs`, `recycle.rs`, `protected_inside.rs` |
| REQ-034 | Tests del registro de operaciones JSON Lines | pass | `crates/cleaner/src/oplog.rs` (tests del módulo), `CleanupView.test.tsx` (`export_oplog()` y ruta original), `src-tauri/src/state.rs` |
| REQ-035 | Test de que el seed no tiene limpieza de registro ni WinSxS manual | pass | `crates/rules/tests/seed.rs`; `docs/security/threat-model.md` |
| REQ-036 | `mt.exe` sobre el instalado + arranque sin UAC | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-036): manifiesto `asInvoker`, instalación por usuario sin elevar (`/S /UPDATE`); `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`): arranque sin destello blanco (0 % de píxeles blancos a 700, 1200 y 2000 ms) |
| REQ-037 | `check-i18n-keys` + tests de cambio de idioma | pass | `scripts/check-i18n-keys.mjs` (en `supply-chain`), `src/i18n/i18n.test.tsx`; e2e v2 prueba 10 (es/en al instante) |
| REQ-038 | Tests de nombres y explicaciones de reglas por idioma | pass | `src/i18n/i18n.test.tsx` «formato por idioma (REQ-038)», `crates/rules/tests/seed.rs` |
| REQ-039 | Revisión del repositorio (README y guía en es/en, identificadores en inglés) | pass | existen `README.md`, `README.es.md`, `docs/guide.es.md`, `docs/guide.en.md`, `docs/privacy.*`, `docs/signing.*`, `SECURITY.*`; commits y código en inglés. Sin una revisión formal registrada; la hace la puerta de conformidad |
| REQ-040 | `spacewise-cli bench C:` + e2e del escaneo completo de C: | skip | Bench en frío tras reiniciar: requiere hardware/admin/reinicio; prueba manual del usuario. Medido sobre la app instalada con caché caliente: `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`), escaneo de C: en 38 s; `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-040): 38 s con la mayor parada sin avance de 22 s, cumple el umbral de caché caliente (< 2 min). Bench anterior: 14,0 s caliente y 52,4 s tibia (T9 y T39) |
| REQ-041 | Bench: pico de memoria del motor; `msedgewebview2` tras escanear | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-041): 173 MiB de Private Working Set tras escanear; motor 817-824 MiB < 1 GB en el bench (T9, T39) |
| REQ-042 | Primer progreso < 3 s y navegación < 200 ms | pass | bench: primer progreso 3-7 ms en C: y D:; `e2e/perf.spec.ts` 65,9 / 42,5 / 48,1 ms (umbral 200 ms, simulador) |
| REQ-043 | Bench D: y escaneo de D: en la app instalada | pass | bench D: 1,3-1,6 s caliente (< 2 min); e2e v2 final (`2c79b7a`): escaneo de D: en 3 s (la barra se recoge en REQ-005); el bench en frío: requiere hardware/admin/reinicio; prueba manual del usuario |
| REQ-044 | `signtool verify /pa` con certificado de prueba + `mt.exe` + revisión de `release.yml` | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-044): instalador y `Spacewise.exe` firmados con marca de tiempo y versión 0.1.0; el instalador, el exe del portable y el CLI del instalador llevan la misma huella. Firma de PRUEBA local (`SPACEWISE_SIGN_MODE=test`, la raíz no es de confianza); la release la firma la CI. `release.yml` revisado sin certificado de prueba |
| REQ-045 | Firma de producción con Azure Artifact Signing | skip | no verificable en v0.1.0: la firma de producción con Azure no está configurada; la release se anuncia «sin firma Authenticode de producción» (`scripts/release/make-release-files.mjs`, `docs/signing.*`, T35) |
| REQ-046 | Plugin `updater` y publicación en GitHub Releases | skip | primera release (T24): `release.yml` no se ha ejecutado nunca (solo corre con un tag); `latest.json` real no probado. Revisado: `src-tauri/src/updater_ipc.rs`, `scripts/release/make-release-files.mjs` |
| REQ-047 | `check-exact-versions` | pass | `scripts/check-exact-versions.mjs` (comando `supply-chain`), `pnpm-workspace.yaml`; `pnpm check:scripts` del 2026-12-03 en verde |
| REQ-048 | Conexiones TCP/UDP de la app con actualizaciones apagadas | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-048): 0 conexiones no permitidas con actualizaciones apagadas; tests en `src-tauri/src/updater_ipc.rs` y `updater.rs` |
| REQ-049 | Tests de la carpeta de datos + comprobación en la instalada | pass | Tests: `src-tauri/src/data_dir.rs`, `src-tauri/src/ipc/tests.rs`. `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-049): nada fuera de lo previsto; portable todo en `data\`, instalada en `%LOCALAPPDATA%\Spacewise` |
| REQ-050 | Tests del borrado definitivo solo en reglas permitidas | pass | `CleanupView.test.tsx` «borrado definitivo (REQ-050)» (no aparece en `revisar`, dos diálogos, `Cancelled` no borra), `crates/cleaner/tests/decide.rs`, `crates/rules/tests/policy.rs` |
| REQ-051 | Revisión: licencia MIT, repo público, sin rutas personales | pass | `LICENSE` (MIT), `README.md`, `scripts/check-personal-paths.mjs`; repo público desde el 2026-12-03 (memoria del proyecto). `node scripts/check-personal-paths.mjs` en verde hoy (2026-12-03) |
| REQ-052 | Tests de la comprobación al arrancar y del interruptor | skip | primera release (T24): petición real a `latest.json` e instalación passive sin probar. Tests: `src-tauri/src/updater.rs`, `updater_ipc.rs`, `UpdateDialog.test.tsx` y `SettingsScreen.test.tsx` (24 tests) |
| REQ-053 | Revisión de la configuración NSIS + navegación en Windows 11 x64 | pass | `src-tauri/nsis/installer.nsi` y `hooks.nsh` (comprobación de la compilación 19045 y de x64); e2e v2 final `2c79b7a` (20 navegaciones y teclado) en Windows 11 x64. Windows 11 comprobado; Windows 10 22H2 no comprobado (no hay equipo con ese sistema) |
| REQ-054 | Revisión contra el contrato de dirección visual + comparación con maquetas | pass | Contrato aprobado: `design/APPROVED`, `design/direction.md`. `e2e/installed/visual.mjs`: 18 de 18 capturas reales de la app instalada en claro y oscuro (`test-results/visual/`); tema claro `rgb(233,236,234)` y oscuro `rgb(18,22,23)` en `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`). Diferencias frente a las maquetas: ver `design/fidelity-audit-2026-12-03.md` |
| REQ-055 | Revisión del modelo de amenazas en es y en | pass | `docs/security/threat-model.md` y `threat-model.en.md` existen, con IDs de hallazgo por amenaza y requisito/tarea; `security-review-t19.md` y `security-review-t23.md` |
| REQ-056 | Tests de CSP y de nombres maliciosos en el WebView | pass | `e2e/hostile.spec.ts` (HTML con `onerror`, `<script>`, RLO, plantillas), `src/main.tsx`, `src-tauri/src/window.rs`, ESLint (sin `innerHTML` ni `react/no-danger`) |
| REQ-057 | Tests de capabilities con solo los comandos propios | pass | `src-tauri/src/ipc/tests/contract.rs`, `ipc/open.rs`, `shell_open.rs`; `CleanupView.test.tsx`; `pick_marker_folder` solo envía el nombre del marcador |
| REQ-058 | Tests de verificación de firma del updater | skip | primera release (T24): el rechazo de un paquete con un byte alterado no se ha probado. Código: `src-tauri/src/updater_ipc.rs`, `scripts/release/make-release-files.mjs`; `scripts/check-signing-key.mjs` |
| REQ-059 | Instalación por usuario con ACL; carga de DLL | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-059 y REQ-059 instalación): 0 ACE de escritura para otros en la instalación; 10 DLL canario junto al exe, 0 cargadas desde la carpeta; `/DEPENDENTLOADFLAG:0x800` y CFG (T39); `crates/cleaner/src/ffi/acl.rs` |
| REQ-060 | Tests de datos locales con ACL propia | pass | `crates/cleaner/src/oplog.rs`, `crates/cleaner/src/env.rs`, `src-tauri/src/data_dir.rs`; T39: DACL protegida en la portable |
| REQ-061 | `check-unsafe` y revisión del módulo `ffi` | pass | `scripts/check-unsafe.mjs`, módulos `ffi` por crate (`crates/scanner/src/ffi`, `crates/cleaner/src/ffi`, `crates/rules/src/ffi`, `src-tauri/src/ffi`) |
| REQ-062 | Tests de validación de entradas con límites | pass | `crates/rules/build.rs` (seed ≤ 1 MB), `crates/rules/tests/seed.rs`, `src-tauri/src/ipc/tests.rs`, `crates/scanner/tests/walk_limits.rs` |
| REQ-063 | Revisión de `ci.yml` (cargo-deny, pnpm audit) | pass | `.github/workflows/ci.yml` líneas con `cargo deny check` y `pnpm audit --audit-level=moderate`, `known-tools.yml`, `scripts/check-workflows.mjs` en verde (T34, T35); el comando `supply-chain` va aparte en `## Commands` |
| REQ-064 | Tests de argumentos de la segunda instancia | pass | `src-tauri/src/single_instance.rs` (tests del módulo) |
| REQ-065 | Revisión de `SECURITY.md` en es y en + informes privados activos | pass | `SECURITY.md` y `SECURITY.es.md` existen; `gh api repos/ZahiriNatZuke/spacewise/private-vulnerability-reporting` devuelve `{"enabled":true}` (2026-12-03) |
| REQ-066 | Tests del CLI sobre la librería compartida | pass | `crates/cli/tests/clean_cli.rs`, `scan_tasks.rs`, `bench.rs`; el CLI usa `scanner`, `rules`, `cleaner` |
| REQ-067 | Tests del Programador de tareas real + CLI sin consola | pass | `crates/scheduler/tests/real_scheduler.rs`; manual 2026-12-02 15:27: `spacewise-cli.exe scan` imprime JSON sin redirección; e2e v2 prueba 11 PASA; T39 tarea a +2 min corrió con resultado 0 |
| REQ-068 | Tests de modo por defecto «solo escanear y avisar» y freno | pass | `src/ipc/mock.test.ts`, `schedule.test.tsx` (18/18), `src-tauri/src/ipc/tests/scheduled.rs`; T39: `outcome: scanned`, `mode: scan_only` |
| REQ-069 | Toast de Windows y resumen al abrir la app | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-069): toast registrado en la base de notificaciones para `io.github.spacewise.app`; `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`): tarea programada «solo escanear y avisar» con `LastTaskResult` 0, aviso en la app y tarea borrada. Código: `crates/cli/src/scheduled.rs`, `LastResult.tsx` |
| REQ-070 | Tests de la acción de la tarea con ruta absoluta | pass | `crates/scheduler/tests/real_scheduler.rs`, `double.rs`, `crates/scheduler/src/definition.rs`; T39: tarea `clean --task` en `\Spacewise\<SID>\` |
| REQ-071 | Tests de crear, editar, ver y borrar tareas desde Ajustes | pass | `schedule.test.tsx` (18/18), `src-tauri/src/ipc/tests/scheduled.rs`; e2e v2 prueba 11 (creada y borrada desde Ajustes) |
| REQ-072 | Sin autoarranque ni procesos residentes | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-072): nada residente; `e2e/installed/run-v2.mjs` 13 de 13 PASA (`2c79b7a`, 2026-12-03; `test-results/run-v2-final.log`, `test-results/installed-v2/report.json`): 0 tareas quedan en el Programador. Desinstalar y que desaparezca `\Spacewise\`: prueba manual del usuario (sección C). Tests: `crates/scheduler/tests/real_scheduler.rs` |
| REQ-073 | Tests de hash/firma antes de lanzar un `.exe` externo | pass | `crates/cleaner/tests/verify.rs`, `command.rs`, `crates/cleaner/src/verify/hash.rs`; `node_zip_npm.rs`, `python_isolation.rs` |
| REQ-074 | Tests de JS sin `.cmd` (node + script) | pass | `crates/cleaner/tests/verify.rs`, `node_zip_npm.rs`, `crates/cleaner/src/verify/corepack.rs`. Con `npm cache clean` real y sin `cmd.exe` en el árbol: e2e v2 final (`2c79b7a`, prueba 8: limpieza real de la caché de npm de 8,3 GB con `node.exe`, sin `cmd.exe`) |
| REQ-075 | Tests de la tabla de hashes incrustada | pass | `scripts/known-tools/update.test.mjs`, `crates/cleaner/build_support/known_tools.rs`, `.github/workflows/known-tools.yml` |
| REQ-076 | Tests de los tres estados de verificación | pass | `CleanupView.test.tsx` «herramientas de versión desconocida (REQ-076)», `crates/cleaner/tests/verify.rs`, `src-tauri/src/cleanup.rs`. «Verificada» para `node.exe` en la app real: e2e v2 final (`2c79b7a`, prueba 8: limpieza real de la caché de npm de 8,3 GB con `node.exe`, sin `cmd.exe`) |
| REQ-077 | Tests de entorno y carpeta de trabajo del proceso hijo | pass | `crates/cleaner/tests/child_env.rs`, `verify.rs`, `crates/cleaner/src/child_env.rs` |
| REQ-078 | Tests del cerrojo de una sola limpieza por usuario | pass | `crates/cleaner/src/ffi/mutex.rs`, `crates/cli/tests/cli_running.rs`, `CleanupView.test.tsx` «con otra limpieza en curso… desactivado (REQ-078)» |
| REQ-079 | Zip portable, `check-signatures.ps1` y `test-portable.ps1` | pass | `e2e/installed/final-checks.mjs` 12 de 12 PASS (`test-results/final-checks/summary.md`) (REQ-079): zip exacto de 5 ficheros, `data\` con DACL solo usuario y SYSTEM, 0 cambios en registro y fuera de la carpeta, firma igual a la del instalador. Procmon sobre el portable: prueba manual del usuario (sección C), sin lecturas de Procmon hechas |
| REQ-080 | Tests del estado del motor y de la lista de discos | pass | `src-tauri/src/ipc/tests.rs` (`a_cancelled_scan_keeps_the_last_finished_result`, `a_failed_scan_keeps_the_last_finished_result`), `DriveList.test.tsx`; app instalada: `e2e/installed/run-v2.mjs` 13 de 13 PASA, discos con orden, nombres y tamaños |

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| build | no ejecutado | pass | compilación firmada local y pruebas sobre la app instalada del 2026-12-03, ver Verificación final v0.1.0. Comando: `cargo build --workspace && pnpm vite build` |
| package | no ejecutado | pass | compilación firmada local y pruebas sobre la app instalada del 2026-12-03, ver Verificación final v0.1.0. Comando: `pnpm tauri build` |
| test | `cargo test --workspace`; `pnpm exec vitest run --maxWorkers=2` | pass | 2026-12-03 (`2c79b7a`): cargo 719 pasados, 0 fallidos, 1 ignorado; vitest 366 de 366 en 21 ficheros |
| e2e | no ejecutado | pass | compilación firmada local y pruebas sobre la app instalada del 2026-12-03, ver Verificación final v0.1.0. Comando: `pnpm playwright test --workers=1` y `pnpm e2e:installed` |
| lint | `pnpm lint`; `cargo clippy --workspace --all-targets -- -D warnings` | pass | 2026-12-03 (`2c79b7a`): ESLint 0 avisos; Clippy terminó sin avisos ni errores (código 0). El fallo anterior de `src-tauri/src/data_dir.rs:91` se midió con el fichero a medio editar |
| format | `pnpm exec prettier --check .`; `cargo fmt --all -- --check` | pass | 2026-12-03: prettier sin diferencias, cargo fmt sin diferencias |
| typecheck | `pnpm typecheck` | pass | 2026-12-03: `tsc -b --noEmit` sin errores |
| supply-chain | `pnpm check:scripts`; `cargo deny check`; `pnpm audit` | pass | 2026-12-03: los 8 scripts OK (versiones exactas, i18n, rutas personales, workflows, clave del updater, unsafe, NSIS); cargo deny: advisories, bans, licenses y sources ok; pnpm audit sin vulnerabilidades conocidas |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable. (clippy, ESLint, prettier, cargo fmt y tsc pasan en `2c79b7a`)
- [x] Secret scanning passes. (`check-personal-paths`, `check-signing-key`; `pnpm audit` y `cargo deny` sin hallazgos)
- [x] No unrelated changes are present. (los commits del cambio solo tocan el producto, sus pruebas y su documentación)

## Puerta de rendimiento (T9)

Máquina de referencia, binario release de `c31fb78`, `spacewise-cli bench <unidad>` con `pesado.sh` y la máquina
tranquila (2026-12-02, 14:50 hora de Uruguay). Caché caliente salvo la 1.ª pasada de C:; la fría tras reiniciar se
repite en T39. C: tiene hoy 6,98 M entradas (la referencia de REQ-040 decía 3,6-4,8 M).

| Unidad | Pasada | Entradas | Total | Pico de memoria | Árbol | Primer progreso | Denegados |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C: | 1 (tibia) | 6 980 502 | 79,1 s | 1 218 MiB | 510 MiB | 4 ms | 143 |
| C: | 2 | 6 980 528 | 14,0 s | 1 197 MiB | 510 MiB | 3 ms | 143 |
| C: | 3 | 6 980 534 | 13,8 s | 1 211 MiB | 510 MiB | 3 ms | 143 |
| D: | 1 | 1 216 713 | 2,4 s | 302 MiB | 167 MiB | 3 ms | 8 |
| D: | 2 | 1 216 713 | 1,4 s | 305 MiB | 167 MiB | 2 ms | 8 |
| D: | 3 | 1 216 713 | 1,5 s | 309 MiB | 167 MiB | 2 ms | 8 |

- REQ-040 (C: < 2 min en caliente): **pasa**, mediana 14,0 s.
- REQ-043 (D: < 2 min): **pasa** en caliente, mediana 1,5 s; la fría, en T39.
- REQ-042 (primer progreso < 3 s): **pasa**, 3 ms.
- REQ-041 (pico < 1 GB): **falla** en C:, mediana 1 211 MiB. El exceso viene de la construcción del árbol, cuando
  conviven la lista plana del recorrido y el árbol; en curso la reducción (nombres en una arena compartida desde el
  recorrido). Se vuelve a medir tras el cambio.

Tras la reducción de memoria (nombres en una arena compartida, `RawEntry` de 72 B, árbol construido en el sitio),
misma máquina, 2026-12-02 15:20 hora de Uruguay:

| Unidad | Pasada | Entradas | Total | Pico de memoria | Árbol | Primer progreso |
| --- | --- | --- | --- | --- | --- | --- |
| C: | 1 | 6 980 858 | 14,3 s | 865 MiB | 510 MiB | 3 ms |
| C: | 2 | 6 980 857 | 13,4 s | 854 MiB | 510 MiB | 3 ms |
| C: | 3 | 6 980 856 | 13,3 s | 1 066 MiB | 510 MiB | 3 ms |
| D: | 1 | 1 220 613 | 1,3 s | 229 MiB | 167 MiB | 2 ms |

- REQ-041: la mediana (865 MiB) **pasa**, pero una pasada de tres supera 1 GB. Probable causa: la duplicación de
  capacidad del `Vec` de entradas durante el recorrido (copia transitoria). Se trocea la lista para quitar ese pico.

Tras trocear la lista de entradas en bloques fijos (sin copia al crecer) y consumirla bloque a bloque al construir
el árbol, 2026-12-02 15:40 hora de Uruguay:

| Unidad | Pasada | Entradas | Total | Pico de memoria | Árbol | Primer progreso |
| --- | --- | --- | --- | --- | --- | --- |
| C: | 1 | 6 983 188 | 13,9 s | 817 MiB | 510 MiB | 7 ms |
| C: | 2 | 6 983 188 | 13,1 s | 817 MiB | 510 MiB | 3 ms |
| C: | 3 | 6 983 188 | 13,4 s | 818 MiB | 510 MiB | 3 ms |

- REQ-041: **pasa** en las tres pasadas (máximo 818 MiB < 1 GB; WebView2 se mide en la UI).
- **Puerta T9 resuelta**: tiempos y memoria dentro de meta sin el fallback `NtQueryDirectoryFile`. Pendiente solo la
  pasada en frío tras reiniciar (C: < 5 min, D: < 2 min), que se repite en T39.

## Comprobaciones manuales

- 2026-12-02 15:27 (hora de Uruguay), REQ-067: el usuario lanzó `spacewise-cli.exe scan <carpeta> --top 3` desde una
  terminal, sin redirección, con el binario de subsistema `windows` del commit `02ec34c`; imprimió el JSON completo
  (60 110 entradas, `target` 12,8 GB como hijo mayor). `AttachConsole(ATTACH_PARENT_PROCESS)` funciona.

## Deviations and residual risk

- **Entorno (2026-12-02):** en esta máquina, tras `cargo test -p spacewise-cli` el ejecutable
  `target\debug\spacewise-cli.exe` recién enlazado queda sin poder leerse ni ejecutarse («Acceso denegado», os
  error 5), así que fallan los tests de integración que lo lanzan (`bench`, `clean_cli`, `scan_tasks`). Con
  `cargo build` no pasa, y ejecutados directamente desde `target\debuguild\spacewise-cli\<hash>\out\` los 10
  pasan. Mismo síntoma que el `cargo install cargo-deny` fallido (script de build recién enlazado). **Confirmado
  por el usuario (2026-12-02): Kaspersky borraba y bloqueaba artefactos del build.** Remedio: exclusión de
  `D:\Projects\spacewise	arget` en Kaspersky. Riesgo para la release: la heurística de un antivirus puede marcar
  también los binarios publicados; la firma de código (pendiente de decidir) y comprobarlos con antivirus antes de
  publicar entran en T35/T39.

- Record skipped checks, known limitations, and why the evidence is still sufficient or not.

## T24 — sin probar hasta la primera release

El updater (T24) no se puede probar del todo hasta que exista una release publicada. Quedan pendientes estos puntos:

- La petición real a `latest.json` contra el endpoint publicado.
- El rechazo de un paquete con un byte alterado (firma minisign no válida → instalación bloqueada).
- La instalación con `installMode: passive`.
- Comprobar con `netstat` que con el interruptor de actualizaciones apagado no hay ninguna conexión.
- Pasar gitleaks para confirmar que la clave privada del updater no está en el repo.
- Activar `bundle.createUpdaterArtifacts` al activar el bundle.
- Subir la clave privada como secreto cifrado del repo cuando haya remoto.

## T28 — base de la UI (2026-12-02 21:44, hora de Uruguay)

- `pnpm typecheck` y `vitest run` (102 tests, incluidos cambio de idioma, `1,5 GB` frente a `1.5 GB`, `prefers-color-scheme`, `prefers-reduced-motion`, teclado y `untrusted-text` con `<img src=x onerror=alert(1)>`, `{{7*7}}`, `${x}`, U+202E y `\u0007`) en verde; `check-i18n-keys` y `check-exact-versions` en verde; prettier en verde sobre lo tocado.
- Las reglas de ESLint nuevas (cadenas literales en JSX, colores literales, `innerHTML`/`insertAdjacentHTML`, `react/no-danger`) se comprobaron con un fichero de prueba que las dispara todas.
- Fuera de T28 y sin tocar: `pnpm lint` falla en `scripts/known-tools/verify-shasums.mjs` (`preserve-caught-error`) y `prettier --check` marca `src/ipc/mock.ts` y `src/ipc/types.ts`.
- Pendiente: el criterio de «arranca en el mock con los dos temas» se cubre con tests de jsdom; no se miró en un navegador real. El umbral relativo de «otros» no es de T28 (queda para T29).


## T30 - Explorador sunburst/treemap (2026-12-02)

- `src/features/explorer/`: `Explorer.tsx`, `layout.ts` (d3-hierarchy), `explorer.css`, `Explorer.test.tsx` (7 tests).
- Verificado: `vitest run src/features/explorer` 7/7 (otros no se expande, nodo protegido con candado y sin acciones, entrar/migas/Backspace/Escape, flechas y Enter, nombre con RLO neutralizado en etiqueta, migas y tooltip, mosaico); `pnpm typecheck` y `pnpm lint` sin errores en el area; `prettier --check` limpio.
- Pendiente: montar `Explorer` en `Shell.tsx` (falta `scanId` en el estado, de T29); la medida de 200 ms es de T34.

## T33 - Ajustes de programación y resultado de la última ejecución (2026-12-02)

- `src/features/schedule/`: `SchedulePanel.tsx`, `LastResult.tsx`, `model.ts`, `schedule.css`, `index.ts`, `schedule.test.tsx` (18 tests).
- Verificado: `vitest run src/features/schedule` 18/18 con el cliente simulado: crear con valores por defecto envía `scan_only` y freno activo 3x, 1 GiB, N = 5; la lista de reglas solo ofrece `seguro` ejecutables (con su estado de verificación en las `command`); el freno se cambia o se desactiva y los valores fuera de rango no se envían; editar llama a `update_scheduled`; borrar pide confirmación y solo entonces llama a `delete_scheduled`; el resumen de la última ejecución sale al abrir (aviso, reglas, reglas frenadas, avisos, fallos) con texto no confiable literal; versión portable sin ofrecer crear.
- `eslint`, `prettier --check` sobre mis ficheros y los JSON de i18n, y `tsc` sin errores en `src/features/schedule`.
- Pendiente: montar `SchedulePanel` desde Ajustes (`api`, `drive`, `scanId`); la sección debe ocultarse en portable (T42, ya cubierto aquí con el aviso). La próxima ejecución se calcula en la UI con frecuencia y hora porque el IPC no la da; la última ejecución usa `get_scheduled_result`. No hay seguimiento de «resultado ya visto»: el aviso sale en cada apertura hasta cerrarlo.

## T29 - Lista de discos y resumen (2026-12-02)

- `src/features/summary/`: lista de discos, escaneo con progreso y Cancelar (`cancel_scan`), barra por categorías con leyenda y vista de tabla, recomendaciones. 9 tests en verde (progreso con eventos simulados, cancelación, un segmento y una entrada de leyenda por categoría no vacía, 6 recomendaciones del mock en orden y con sus campos, candado sin botones, umbral relativo). Eslint y prettier limpios; `pnpm typecheck` solo falla en `CleanupView.test.tsx` (otra tarea).
- Umbral de «Otros» relativo: `max(1 % de la capacidad, 64 MiB)`; spec.md (REQ-012) y design/dataviz.md actualizados. El backend (`PruneConfig`) no se tocó aquí.
- Pendiente: `protected` no existe en `NodeView` ni en `CandidateDto`; el candado se pinta si el campo llega (tipo local). El DTO no trae nombre ni «qué se pierde»: hay textos por regla en i18n para las 6 reglas del mock. Faltan costillas cada 10 GB y el tooltip de la barra. `scanId` vive en el hook local, no en `state.tsx` (T30 lo necesita). No se miró en un navegador real.

## T35 - Instalador NSIS, release y enlazado endurecido (2026-12-02)

- Binario: `mainBinaryName: "Spacewise"` en `tauri.conf.json`; el instalador instala `Spacewise.exe` (sin `spacewise-app.exe`) y el acceso directo lo abre. Nada más dependía del nombre (el CLI y la app resuelven rutas en tiempo de ejecución).
- CLI en el instalador: `spacewise-cli.exe` ya no es `bundle.resources` (tauri-build exige que exista al compilar y rompía clippy y test en un checkout limpio); lo copia `installer.nsi` con `File` desde `target\release` y lo borra el desinstalador. El CLI release debe compilarse antes de `tauri build` (lo hace `release.yml`).
- Enlazado: `/DELAYLOAD` por binario desde `build.rs` (`src-tauri` y `crates/cli`); `.cargo/config.toml` conserva CFG, ASLR, High Entropy VA y `/DEPENDENTLOADFLAG:0x800`. Sin LNK4199. `dumpbin /imports` y `/loadconfig`: la app carga en diferido msimg32, crypt32, bcrypt, dwmapi y wintrust; el CLI bcrypt, wintrust, crypt32 y psapi (la app no importa psapi). Ambos con `Dependent Load Flag 0800` y CFG.
- `scripts/installer/test-update-hook.ps1` (con `pesado.sh`): instala, registra una tarea en `\Spacewise\<SID>\` (con `Register-ScheduledTask` porque `spacewise-cli` no tiene comando para crear tareas), `/S /UPDATE` la conserva, `uninstall.exe /S` la quita (vía `spacewise-cli tasks remove-all`), y no queda carpeta, clave `Uninstall`, acceso directo ni tareas. Superada; PC limpia.
- `.github/workflows/release.yml` (por tag `v*`; job `build` con `contents: read` y job `release` con `contents: write`; `update.mjs --check`, `cargo build --locked`, firma del updater con los secretos, `latest.json`, `SHA256SUMS`, `sbom.cdx.json`, notas «sin firma Authenticode de producción») y `scripts/release/make-release-files.mjs`. `check-workflows` en verde. **No ejecutado** (solo corre con un tag real).
- `cargo clippy --workspace --all-targets` con los lints de CI en un árbol sin CLI release: verde. `cargo test -p spacewise-cli -p spacewise-app`, `cargo fmt --check`, `pnpm check:scripts` y `check-personal-paths`: verdes. `pnpm tauri build` con `beforeBuildCommand` vacío sobre el `dist/` existente (el frontend estaba a medias).
- Pendiente de T35: firma de prueba real con `signtool` y `signtool verify`; `mt.exe` (`asInvoker`) y `icacls` sobre el instalado; paquete portable (T42); prueba de espera/terminación del CLI retenido (código 4); antivirus (Kaspersky) sobre el instalador; DLL canario `version.dll` junto a los `.exe`; firma Authenticode de producción con Azure (REQ-045 sigue sin verificar); primera ejecución real de `release.yml` (SBOM de npm con `pnpm sbom` y de Cargo desde `cargo metadata`, sin `cargo-cyclonedx`, a revisar).

## T32 — Ajustes y diálogo de actualización

- Tests: `src/features/settings/SettingsScreen.test.tsx` y `src/features/update/UpdateDialog.test.tsx` (24 tests, vitest, cliente simulado): tamaño en disco/lógico en el estado compartido, idioma, marcadores (`{SteamLibrary}` llama a `set_settings`, valor rechazado muestra su motivo), apagar actualizaciones persiste, borrar datos pide confirmación y avisa de las tareas programadas, resultado con `tasks_removed` y `tasks_failed`, notas de versión con HTML pintadas como texto literal.
- `eslint` y `prettier --check` sobre los ficheros de T32 limpios; `tsc` sin errores en ellos.
- Pendiente fuera de T32: los totales reales leen `state.sizeMode` cuando T29/T30 los pinten.

## T31 — Vista previa, confirmación y resultados (`src/features/cleanup/`)

Estado: implementada y probada con el mock; **sin marcar `[x]`** porque faltan cuatro datos del IPC (ver abajo).

- Vitest `src/features/cleanup`: 18 tests verdes. Cubren REQ-023 (solo `seguro` preseleccionado), REQ-022 (guía con «Copiar»,
  sin botón de ejecutar), REQ-001 (extraíble sin casilla ni botón), REQ-050 (no aparece en `revisar`; primer diálogo con lista y
  tamaño; `run_cleanup` no se llama hasta continuar; `Cancelled` del diálogo nativo no borra nada), REQ-076 (aprobación con
  `plan_id` y `tool_id`; `untrusted` no se ejecuta), REQ-078 (confirmar desactivado con otra limpieza en curso), cerrar sin
  confirmar no llama a `run_cleanup`, dry-run, `contents_moved_to_recycle_bin`, vaciar la Papelera con confirmación propia,
  `export_oplog()` sin argumentos y la ruta original en el registro.
- `pnpm typecheck` verde. `pnpm lint` sin errores en `src/features/cleanup/` (otros ficheros ajenos fallan). Prettier verde.
- Huecos del IPC (no inventados en el frontend): (1) `CandidateDto` no trae el texto `command` de las reglas `guide_only` ni la
  acción oficial de las informativas; (2) no existe un comando de lista cerrada para abrir `ms-settings:`; (3) `CleanItemDto` no
  trae `untrusted_after`, solo aparece en el `detail` del registro (la UI lo lee de ahí y también del informe si el backend lo añade);
  (4) la pantalla no está montada en `Shell.tsx` porque el estado de la app aún no guarda el `scanId` (lo aporta T29).

## T34 - Pruebas end-to-end, rendimiento, nombres maliciosos y accesibilidad (2026-12-02)

Herramienta: Playwright 1.65.1 + `@axe-core/playwright` 4.14.1 (ya estaban en `package.json`), Chromium headless con un solo worker,
contra el servidor de Vite (`webServer` en `playwright.config.ts`) y el simulador de `src/ipc/mock.ts`. Tests en `e2e/`; se lanzan
con `pnpm exec playwright test` (con el cerrojo `pesado.sh` en local; paso propio en `ci.yml`). Resultado: 8 de 8 verdes.

- **Recorrido principal** (`e2e/journey.spec.ts`): escanear, entrar tres niveles y volver por migas y por `Backspace`; abrir y cerrar la
  vista previa no llama a `run_cleanup`, `dry_run` ni `empty_recycle_bin`; simulación sin tocar nada; Ajustes.
- **Rendimiento (REQ-042)** (`e2e/perf.spec.ts`, `performance.mark` del clic a dos fotogramas pintados, 40 hijos y 4 niveles del
  simulador, servidor de desarrollo sin minificar): umbral 200 ms; medidas 65,9 / 42,5 / 48,1 ms (otras pasadas: 72,3 / 49,4 / 45,8).
  Escanear y mostrar el resumen con el simulador: 99 a 194 ms. Es un simulador pequeño; el escaneo grande real lo mide T9.
- **Nombres maliciosos (REQ-056)** (`e2e/hostile.spec.ts`, datos con `?hostile=1` vía `src/ipc/hostile.ts`): HTML con `onerror`,
  `<script>`, plantillas, RLO, control, U+2028, 300 caracteres sin espacios, Unicode combinante y `javascript:`. Se ven literales en
  resumen, explorador (aria-label y tooltip, anillos y mosaico), limpieza y vista previa; sin `__pwned`, sin `img`/`script`/`iframe`
  inyectados, sin caracteres bidi o de control crudos en el DOM y sin desbordamiento horizontal. Hallazgo arreglado: el `aria-label`
  de las casillas de Limpieza llevaba la ruta cruda (ahora `untrustedLabel`); los mensajes de error de Ajustes y de la actualización
  ahora también pasan por `UntrustedText`.
- **Accesibilidad (axe, etiquetas wcag2a, wcag2aa, wcag21a, wcag21aa, wcag22aa y best-practice)** (`e2e/a11y.spec.ts`): es y en,
  claro y oscuro (cuatro pasadas) sobre resumen sin y con resultados, explorador (anillos, tooltip y mosaico), limpieza, vista previa,
  resultado de simulación y de limpieza, vaciar la Papelera, Ajustes, borrar datos locales, formulario de tarea programada y diálogo
  de actualización. Cero violaciones tras arreglar: contraste del detalle de la unidad activa en el carril (4,17:1, ahora tinta clara)
  y de la segunda línea de las etiquetas del mosaico sobre «personal» (3,84:1; el color ahora va en `color` y `fill: currentColor`).
- **Teclado** (`e2e/keyboard.spec.ts`): saltar al contenido, elegir unidad, escanear, Alt+2, flechas, Enter y Backspace en el
  explorador, casilla con Espacio, vista previa con Enter y cierre con Escape, cambio de idioma. Hallazgo arreglado: el diálogo de la
  vista previa (`cleanup/Modal.tsx`) no atrapaba Tab; ahora lo hace en círculo.
- Soporte de prueba solo en `pnpm dev` fuera de Tauri: `src/main.tsx` expone `window.__mockCalls` y acepta `?hostile=1` y `?update=1.2.3`.
  `vite.config.ts` limita `optimizeDeps.entries` a `index.html` (antes escaneaba maquetas y `target/`).
- Comprobaciones: `pnpm typecheck` y `vitest` (245 tests) verdes; `prettier --check` verde salvo `src/ipc/mock.ts` (del backend);
  `pnpm lint` falla solo en `src/ipc/contract.test.ts:70` (del backend, `{}` vacío). `node scripts/check-workflows.mjs` verde.

## T39 - Instalador final y comprobaciones automáticas (2026-12-03, 09:10-09:27 hora de Uruguay)

Commit de partida `94d366b`. Parte automatizable de T39; los puntos que piden al usuario están al final.
Firma de **prueba local** (`CN=Spacewise Local Test`, certificado nuevo en el almacén del usuario; la raíz no es de confianza,
así que `Get-AuthenticodeSignature` da `UnknownError`/«raíz no compatible» y no `Valid`; la firma de producción sigue pendiente de Azure).

| Punto | Resultado | Cifra |
| --- | --- | --- |
| Build release firmado del instalador NSIS | pasa | `Spacewise_0.1.0_x64-setup.exe`, 4 266 136 B, SHA-256 `C4EA3F57...995E5A`; firmado (`signtool verify /pa`: solo falla la confianza de la raíz de prueba) |
| Zip portable | pasa | `Spacewise-0.1.0-portable-x64.zip`, 6 727 296 B, SHA-256 `B3C9C450...CFA75F`; armado con los `.exe` firmados del instalador (ver hallazgo 1) |
| Instalación silenciosa (`/S`) sin UAC | pasa | proceso sin elevar, código 0, 3 s; carpeta `%LOCALAPPDATA%\Programs\Spacewise` con ACL solo para el usuario, SYSTEM y Administradores |
| `spacewise-cli.exe` junto a `Spacewise.exe` | pasa | firmados los dos y `uninstall.exe`; sin `spacewise-app.exe` |
| Acceso del menú Inicio | pasa | `Spacewise.lnk` apunta a `Spacewise.exe` |
| Nada en `Run` (HKCU ni HKLM) | pasa | ninguna entrada de Spacewise |
| Manifiesto | pasa | `mt.exe`: `asInvoker`, `uiAccess=false` en app y CLI |
| `bench D:` x3 (caliente) | pasa | 1,6 / 1,6 / 1,5 s (mediana 1,6 s < 2 min); 1 301 591 entradas; pico 242 MiB; primer progreso 2,6-3,5 ms |
| `bench C:` x3 (tibia, otras apps abiertas) | pasa | 52,4 / 45,2 / 54,8 s (mediana 52,4 s < 5 min); 7 007 7xx entradas; pico 823-824 MiB < 1 GB; primer progreso 3,0-4,1 ms; 143 denegados |
| Usado de C: del CLI frente a `Get-Volume` (±0,1 GB) | **no aplicable por CLI** | el CLI no imprime «usado del volumen» (solo el contenido recorrido: 290,6 GB en disco frente a 323,8 GB usados según el volumen; el resto son `pagefile`, `hiberfil`, `System Volume Information` y denegados). La comparación de la barra va en la UI: queda para el usuario |
| App abierta, sin escanear (25 s): memoria de los `msedgewebview2.exe` hijos | pasa (en reposo) | 6 procesos hijos, 324 MB de conjunto de trabajo sumado (~196 MB privados); no se pudo medir tras un escaneo porque se hace en la UI |
| Conexiones de red de la app y sus hijos (actualizaciones apagadas) | pasa | 0 conexiones TCP y 0 endpoints UDP (`Get-NetTCPConnection` / `Get-NetUDPEndpoint` por PID) |
| `scripts/installer/test-update-hook.ps1` | pasa | «PRUEBA SUPERADA»: instala, tarea creada, `/S /UPDATE` la conserva, desinstalar la quita y limpia carpeta, clave `Uninstall` y acceso |
| `scripts/portable/test-portable.ps1 -RunApp` | pasa (tras corregir el script, hallazgo 2) | todo en `data\`, `data\EBWebView` creado, DACL protegida, sin `%LOCALAPPDATA%\<identifier>` ni `%APPDATA%\<identifier>`; `tasks`/`--task` salen con 2; `wait-idle` con 0 |
| Registro con la portable (sin Procmon) | pasa, con matiz | foto de `HKCU\Software` antes y después: mismas 21 442 claves; solo cambian dos valores `FriendlyAppName`/`ApplicationCompany` de `Shell\MuiCache`, que escribe el propio Windows al ejecutar cualquier `.exe` desde una ruta nueva. Procmon sigue pendiente para confirmarlo |
| Tarea programada «solo escanear y avisar», app cerrada | pasa (sin toast) | tarea en `\Spacewise\<SID>\` a +2 min con `clean --task`; corrió a la hora (09:22:33), resultado 0, `outcome: scanned`, `mode: scan_only`; 0 procesos de Spacewise después. No se vio el toast ni el aviso en la app (queda para el usuario); `found_bytes` 0 porque la regla `crashdumps` mira la carpeta real de volcados, no mi carpeta de prueba. Tarea, `tasks.json` y resultado de prueba borrados |
| Desinstalar | pasa | `uninstall.exe /S` y el hook de prueba: sin carpeta, sin clave `Uninstall`, sin acceso, 0 tareas `\Spacewise\*` |
| Estado final | instalada | versión 0.1.0 instalada con ese instalador (09:25); 0 procesos y 0 tareas de Spacewise |

### Hallazgos

1. **El `Spacewise.exe` de `target\release` queda sin firmar tras `tauri build`**, aunque el log dice «Successfully signed» y el que va dentro del instalador sí está firmado (14 487 176 B frente a 14 479 360 B). Algo lo reescribe justo después de empaquetar. Consecuencia: el paso «Empaquetar el zip portable» de `release.yml`, que copia `target/release/Spacewise.exe`, metería un `.exe` sin firmar cuando haya firma de producción. Hoy, sin firma Authenticode en la release, no cambia nada. Para esta prueba el zip se armó con los `.exe` instalados. **Sin corregir**: pendiente de decidir cuando se configure Azure (firmar el `.exe` del zip por separado o extraerlo del instalador).
2. `scripts/portable/test-portable.ps1` estaba desfasado: esperaba que `scan` se negara con la carpeta abierta (hoy solo `plan` y los comandos con carpeta de datos se niegan; `scan` escribe un registro de mejor esfuerzo) y no quitaba la ACE de «Todos» al cerrar la carpeta. Corregido (usa `plan` y `icacls /remove`); el producto se comporta como diseñó T38.
3. `createUpdaterArtifacts` se apagó en esta construcción local (como hace `release.yml`): el `.sig` de `target\release\bundle\nsis` es el viejo y no corresponde a este instalador.
4. En PowerShell, `pnpm tauri build ... -- --locked` pierde el `--`; la construcción local se hizo sin `--locked`.
5. **Arreglo del hallazgo 1 (2026-12-03)**. Causa: `tauri build` parchea con el tipo de bundle NSIS y firma una *copia* de `Spacewise.exe` (la que entra en el instalador); el de `target
elease` conserva `__TAURI_BUNDLE_TYPE_VAR_UNK` (sin parchear) y no se firma. `spacewise-cli.exe` ya sale firmado en `target
elease` y en el instalador. Arreglo: `scripts/release/package-portable.ps1` (lo usa `release.yml` y sirve en local) firma con `sign.ps1` los `.exe` sin firma justo antes de comprimir, y `scripts/release/check-signatures.ps1` falla si la huella del firmante de `Spacewise.exe` o `spacewise-cli.exe` del zip difiere de la del instalador (sin Authenticode, los tres deben ir sin firma, y lo dice el log). Se firma el `.exe` sin parchear a propósito: la portable no se actualiza sola y se reconoce por el fichero `portable`, no por el tipo de bundle, así que no debe llevar el marcador NSIS. Evidencia local (modo `test`, build del 09:14): instalador, `Spacewise.exe` y `spacewise-cli.exe` del zip con la misma huella `8DF47DB9...97517E38C816`; con `SPACEWISE_SIGN_MODE=none` y el instalador firmado, el script falla (comprobado); `test-portable.ps1 -RunApp` sobre ese zip: todo bien, la app arrancó y se cerró.

6. **Icono placeholder del andamiaje sustituido por la marca aprobada (2026-12-03)**. `src-tauri/icons/icon.ico` era un placeholder de 126 B (cuadrado azul en el menu Inicio). Ahora hay un maestro `design/icon/spacewise-icon.svg` (+ `spacewise-icon-1024.png`) con las tres barras de la barra de titulo (100 % `action` #F2B200, 70 % y 45 % `rail-ink-2` #A9C3BA, sobre `rail` #173A33), legible a 16 px. `pnpm tauri icon` genero `.ico` y PNG; se borraron los de Android, iOS, macOS y Square*. `tauri.conf.json`: `bundle.icon` con los PNG y el `.ico`, y `nsis.installerIcon`. Instalador y zip portable reconstruidos (modo `test`, misma huella `8DF47DB9...`); instalado encima con `/S /UPDATE` y el icono extraido de `Spacewise.exe` y del acceso del menu Inicio son las barras.

7. **Ventana blanca vacia al abrir la app (2026-12-03)**. Causa: la ventana `main` se crea en Rust (`create: false`, `decorations: false`) y se mostraba antes de que el WebView pintara; `App.tsx` devolvia `null` mientras esperaba `get_settings`, asi que el cuerpo seguia en blanco (captura a 0,7 s: todo `#FFFFFF`; en frio, mas tiempo). Arreglo: (a) `window.rs` crea la ventana oculta con `background_color` del riel (#173A33) y la muestra una sola vez (`Reveal`) al terminar de cargar la pagina, al llegar `app_ready` o a los 4 s (tope); la instancia unica sigue mostrando la ventana existente. (b) Comando nuevo `app_ready` (sin argumentos; en `build.rs`, `main.rs`, capability y `threat-model` F1-16). (c) `index.html` pinta desde el primer instante una pantalla de arranque en linea (icono SVG, «spacewise» con la tipografia de la app, franja fina de carga, claro/oscuro por `prefers-color-scheme`, sin animacion con `prefers-reduced-motion`); `App.tsx` pinta el marco vacio mientras carga el idioma y llama a `app_ready` una vez tras el primer render con contenido, y `splash.ts` hace un fade de 220 ms (minimo 300 ms de vida) y quita el splash del DOM. Pruebas: vitest 290 verdes (fade, minimo, reducir animaciones, `app_ready` una sola vez, error de `app_ready`), `cargo test -p spacewise-app` 149 verdes, clippy sin avisos. Evidencia (instalador firmado en modo `test` instalado encima con `/S /UPDATE`; capturas reales de la ventana, en `scratchpadrranque-*.png`): en tema claro y oscuro, en caliente y en frio (cache de WebView2 vaciada), 0 % de blanco puro en todas las capturas a 0,3/0,7/1,5/3 s y en una serie cada 100 ms (400-2000 ms): la ventana aparece ya con el color del riel/splash (primer cuadro ~0,6 s) y a los ~1,4-2 s el splash se desvanece y queda la app. Tema de Windows restaurado a oscuro (el original).

**Hallazgo 7, segunda vuelta (2026-12-03, 10:08 hora de Uruguay)**. El dueño vio en la app instalada la ventana verde lisa un buen rato y el splash solo un instante. Causa: la ventana se mostraba al terminar la carga del documento (`on_page_load` Finished), antes de que el WebView pintara el splash. Arreglo: (a) `src/splash-boot.ts` (script de módulo propio, no inline por la CSP `script-src 'self'`) hace doble `requestAnimationFrame` tras pintar el splash, anota `__splashPaintedAt` y llama al comando nuevo `splash_painted` (sin argumentos; build.rs, main.rs, capability y `threat-model` F1-16 en los dos idiomas); Rust hace `show()` + `set_focus()` una sola vez (`Reveal`, compartido con `app_ready` y el tope, ahora de 3 s). Se quitó el `show()` de `on_page_load`. (b) El splash usa #173A33 en ambos temas, igual que el fondo nativo de la ventana: sin salto de color. (c) `dismissSplash` respeta un mínimo de 600 ms contado desde el pintado (`SPLASH_MIN_MS`), y luego hace fade de 220 ms con `document.startViewTransition` o con `opacity`; con `prefers-reduced-motion` se quita sin animación. Verificado: vitest (298 en verde, con tests nuevos de mínimo desde el pintado, fade, view transition, reduced-motion, retirada del DOM y del script de arranque), `pnpm typecheck`, eslint y prettier sobre lo tocado, `cargo clippy --all-targets -- -D warnings`, `cargo test -p spacewise-app` (150), `pnpm check:scripts`. Sin verificar todavía en la app instalada (no se reconstruyó): el dueño debe comprobar que al abrir sale primero el splash.

8. **Pantalla de escaneo sin la barra en vivo de la maqueta (2026-12-03, 10:13 hora de Uruguay)**. La maqueta aprobada (`design/screens/resumen-escaneo-*.png`) tenia la barra de estiba llenandose por categoria, la linea de estado, la tabla «Lo más grande hasta ahora» y el progreso en el riel; la app solo mostraba unos numeros. Arreglo: el evento `scan://progress` lleva ahora los bytes por categoria (`categories`, ocho posiciones en el orden de la barra) y la categoria de cada carpeta mayor (`top[].category`), agregados con contadores atomicos por lote, sin copiar el arbol. La UI (`ScanProgress`, `scan-model.ts`) pinta la barra viva con lo no analizado en gris, `role="progressbar"` con `aria-valuenow` (bytes analizados / bytes ocupados, tope 99 %), aviso a lectores de pantalla de diez en diez por ciento, «Cancelar análisis» en la cabecera y «Escaneando… N %» con minibarra y tiempo en el riel. Evidencia: bench `D:` (scan_ms, 5 corridas en caliente, mediana) 1366 ms antes y 1379 ms despues (+1 %, dentro del 5 % de T9); tests de Rust (`walk_progress`, contrato IPC), vitest 298 en verde y e2e `e2e/scan-progress.spec.ts` claro y oscuro con capturas comparadas con la maqueta. Limite: el backend no manda la ruta que se lee en ese instante, asi que falta el «Leyendo D:\…» de la maqueta; las carpetas mayores son los hijos directos de la raiz.

9. **Tema forzable (2026-12-03, 10:30 hora de Uruguay)**. Ajustes tiene ahora «Tema» (Sistema por defecto, Claro, Oscuro): se aplica al momento (`data-tema` en `<html>`, que `tokens.css` ya sabía pintar, y `data-scheme` del marco) y se guarda en el backend (`theme` en los ajustes, formato versión 4; un fichero anterior se lee como Sistema). REQ-017 actualizado. Pruebas: 5 de Rust (migración 3 a 4, guardar y releer, tema desconocido rechazado) y 8 de componente (por defecto, aplica al momento, vuelve atrás si el backend rechaza, tema guardado al abrir, forzado manda sobre Windows, Sistema sigue a Windows). **Sin probar a mano con la app instalada.**
10. **Marcadores fuera de Ajustes (2026-12-03)**. La sección «Rutas de los marcadores» se quitó. Cuando una regla queda desactivada porque no se halló una carpeta, Limpieza lo dice con un botón «Elegir carpeta»: nuevo comando `pick_marker_folder`, que abre el diálogo nativo `IFileOpenDialog` con `FOS_PICKFOLDERS` desde Rust (sin dependencias nuevas), valida la ruta como cualquier ajuste y la guarda; por la interfaz solo viaja el nombre del marcador (REQ-057). Solo se avisa si la herramienta está instalada (Steam: clave `HKCU\Software\Valve\Steam`, `steam.exe` o `libraryfolders.vdf`; proyectos: señales de herramientas de desarrollo o una carpeta hallada); si no, la regla no aparece y no hay aviso. La detección de proyectos ya no depende de una sola carpeta: si no hay una habitual, busca (un nivel, máximo 60 carpetas por sitio) una carpeta con proyectos (`.git`, `package.json`, `Cargo.toml`, `pyproject.toml`, `go.mod`). REQ-020 actualizado. Pruebas: los tres casos por marcador (no instalada, instalada sin carpeta, resuelta) en `crates/rules/tests/resolve.rs` y `candidates.rs`, y 5 de componente de Limpieza (aviso por marcador, elegir, cancelar, error, sin aviso si no hay marcador). **Pendiente a mano:** el diálogo nativo de carpeta y la clave de registro de Steam reales (no hay prueba automática de esas dos cosas).
11. **`{DriveD}` eliminado (2026-12-03)**. Salió del enum de marcadores, de la detección, de los ajustes (un `DriveD` guardado se ignora al leer, versión 4; guardarlo da «marcador desconocido») y del seed. Las dos reglas que lo usaban (`pnpm-store-prune` y `recycle-bin`) llevan ahora el prefijo `{Drive}\`, que el resolvedor expande a una ruta por cada unidad fija (`GetDriveTypeW` y bus, reutilizando la enumeración del scanner). Pruebas: `{Drive}`, `{Drive}\` y `{Drive}\*` no llegan a ser raíz de unidad, una raíz protegida sigue protegida (`C:\Windows\Temp`), sin unidades fijas el patrón queda desactivado, `{DriveD}` ya no resuelve, y la tabla de raíces bloqueadas del seed cubre `C:\$RECYCLE.BIN` y `D:\$RECYCLE.BIN`. REQ-020 actualizado.
12. **Navegación desde Ajustes (2026-12-03)**. Pulsar un disco del riel desde Ajustes no cambiaba de vista (el reductor solo cambiaba la unidad, y nada si ya era la elegida). Ahora siempre lleva al Resumen de ese disco. 6 pruebas de componente (Explorar, Limpieza y Ajustes, con el disco ya elegido y con otro).
13. Observación: `pnpm typecheck` falla en `e2e/scan-progress.spec.ts` (`process` sin tipos de node) y `check-personal-paths` en `design/fidelity-audit-2026-12-03.md`; ambos son ficheros del agente de la pantalla de escaneo, no de este lote.

### Pendiente para el usuario (con la app instalada)

- **Memoria USB:** conéctala; en Discos debe salir como extraíble, se escanea y sus recomendaciones no llevan botón de limpiar.
- **C: y D: y la barra:** abre la app; C: sale primero y su barra debe coincidir con «Usado» de Propiedades del disco (±0,1 GB).
- **Escaneo y cancelación:** escanea C: viendo el progreso y cancela a mitad; mira en el Administrador de tareas que los `msedgewebview2.exe` de Spacewise sumen < 500 MB al terminar.
- **OneDrive «solo en línea»:** escanea una carpeta de OneDrive con archivos «solo en línea»; no deben descargarse.
- **`npm cache clean --force`:** la vista previa debe mostrar «verificada» para `node.exe` y, al ejecutar, no debe aparecer `cmd.exe` en el árbol de procesos (Administrador de tareas o Process Explorer).
- **Papelera:** haz una limpieza `seguro` real con algo prescindible; el resumen separa lo movido a la Papelera y restauras un elemento desde la Papelera usando el registro de operaciones.
- **Cuota de la Papelera (admin):** crea y monta un VHD pequeño desde una consola elevada, activa una cuota menor que un archivo de prueba, limpia ese archivo: debe salir `NotRecycled` y el archivo seguir en su sitio.
- **Actualización con tarea:** crea una tarea en Ajustes, instala encima el instalador (`/UPDATE`, o la actualización de la app) y comprueba en el Programador que la tarea sigue.
- **Tarea con toast:** crea una tarea «solo escanear y avisar» para dentro de 2 minutos con la app cerrada; debe salir el toast, la app debe mostrar el resultado al abrirse y no debe quedar ningún proceso de Spacewise entre ejecuciones.
- **Borrar datos locales:** en Ajustes, «Borrar datos locales»; comprueba que `%LOCALAPPDATA%\Spacewise` queda vacía de datos.
- **Desinstalar:** al final, desinstala desde «Aplicaciones instaladas» y comprueba que la carpeta `\Spacewise\` del Programador de tareas ya no existe.
- **Portable con Procmon:** descomprime el zip en una carpeta propia, crea `portable`, escanea y limpia un candidato `seguro`; Procmon filtrado por `Spacewise.exe`, `spacewise-cli.exe` y sus `msedgewebview2.exe` no debe mostrar escrituras bajo `HKCU\Software\Spacewise`, `Run`, `Uninstall` ni `AppUserModelId`; Ajustes no muestra la programación; sin `portable`, los datos van a `%LOCALAPPDATA%\Spacewise`.
- **Bench en frío:** reinicia la PC y, sin abrir nada, ejecuta `start /wait spacewise-cli.exe bench C:` y `D:` (meta 5 min y 2 min).

### Pruebas e2e v2 contra la app instalada (2026-12-03, 11:26-11:45 hora de Uruguay, commit `4916735`)

Script `e2e/installed/run-v2.mjs` (`pnpm e2e:installed`), app instalada conducida por CDP; informe y capturas en `test-results/installed-v2/` (fuera de git).

| Prueba | Resultado | Cifra |
| --- | --- | --- |
| 1 Arranque | PASA | a 0,7 s sale la pantalla de carga con el logo; 0 % de blanco puro en todas las capturas |
| 2 Escaneo de C: | FALLA | a los 6 min sigue en 99 % con 419,9 GB analizados de unos 301,4 GB ocupados (6,0 M archivos), temporizador congelado en 0:18; no termina |
| 2b Escaneo de D: | PASA | termina en 80 s, pero `aria-valuenow` vale 99 desde la primera lectura y no avanza; 690,4 GB analizados de unos 687,5 GB |
| 3 Cancelar | FALLA | cancelando D: a los 2 s, «Cancelando…» sigue más de 10 s (reintento igual); ya muestra 99 % y 1,18 M archivos a los 2 s |
| 4 Discos | PASA | Sys (C:) 464,9 GB, Data (D:) 931,5 GB, Google Drive (G:) 200 GB, en orden y con el tamaño de `DriveInfo` (±0,1 GB) |
| 5 Navegación | PASA | 20 navegaciones disco/sección y Tab/Enter en el riel |
| 6 Explorar, 7 Resumen y limpieza, 8 caché de npm, 9 Papelera | OMITIDA | esperan el arreglo del escaneo |
| 10 Ajustes | PASA | idioma es/en al instante, tema Claro `rgb(233,236,234)` y Oscuro `rgb(18,22,23)`, Sistema sigue a Windows (oscuro), tamaño en disco/lógico |
| 11 Tarea programada | PASA | tarea de las 11:43, `LastTaskResult` 0, un fichero de resultado, ningún proceso Spacewise vivo antes ni después; el aviso muestra «3 dic 2026, 11:43»; borrada desde Ajustes. Dice «0 B se podrían liberar» en D: |
| 12 Controles | PASA | 7 botones pulsados (solo Ajustes: sin escaneo no hay más), sin errores de consola |

Notas: las capturas de Playwright salen claras porque fuerza `colorScheme: light` (el script ya lo quita); el idioma de la app estaba en inglés al empezar y el script fuerza español.

## Verificación final v0.1.0

Tanda final ejecutada el 2026-12-03 (hora de Uruguay) sobre la app instalada.

Revisión probada: `2c79b7a` · Instalador: SHA-256 `D3BA0FDFDE925978A8172187E97185E2486D3A18392FF74F5CEFF7B6151BE518`, instalado con `/S /UPDATE` a las 13:37 · Windows 11 Enterprise LTSC 10.0.26200 · Fecha: 2026-12-03, 13:37 a 13:41 (hora de Uruguay).

**Repetida sobre el commit etiquetado `v0.1.0` (`2c33f64`)**, que añade las pruebas Playwright al día con el diseño y dos arreglos de accesibilidad en Explorar (contraste de las sub-etiquetas del mosaico y orden de encabezados): instalador SHA-256 `269743F41EBAD91BAA8E1E2975CF5F6E91CDA16B38122168825CF61FA7E347D0`, instalado con `/S /UPDATE` a las 15:00. `run-v2.mjs` 13 de 13 PASA, `final-checks.mjs` 12 de 12 PASS (C: 38 s, 171 MiB, 0 conexiones no permitidas), `visual.mjs` 18 de 18 capturas, Playwright del simulador 15 de 15 y CI de `main` en verde sobre `2c33f64`. Las cifras de las tablas de abajo son de la pasada sobre `2c79b7a`; la repetición no cambió ningún resultado.

El instalador local está firmado con un certificado de PRUEBA (`SPACEWISE_SIGN_MODE=test`); la release de GitHub la firma la CI. El instalador, el exe del portable y el CLI del instalador llevan la misma huella de firma.

### A. Pruebas e2e contra la app instalada (`e2e/installed/run-v2.mjs`, 13 de 13 PASA)

Log `test-results/run-v2-final.log`, informe `test-results/installed-v2/report.json`.

| Prueba | Requisitos | Estado | Cifra |
| --- | --- | --- | --- |
| 1 Arranque (pantalla de carga, sin blanco) | REQ-036 | PASA | 0 % de píxeles blancos a 700, 1200 y 2000 ms |
| 2 Escaneo completo de C: | REQ-005, REQ-011, REQ-040, REQ-041, REQ-042 | PASA | 38 s |
| 2b Escaneo completo de D: | REQ-043 | PASA | 3 s |
| 3 Cancelar a mitad | REQ-005 | PASA | cancelar en 109 ms |
| 4 Discos (orden, tamaño, nombres) | REQ-001 | PASA | discos con orden, nombres y tamaños correctos |
| 5 Navegación (disco/sección, teclado) | REQ-053 | PASA | 20 navegaciones y teclado |
| 6 Explorar (anillos, mosaico, subir nivel, abrir en el Explorador, añadir a limpieza) | - | PASA | mosaico, entrar, subir, Retroceso, panel de detalle, «Abrir en el Explorador» y anillos |
| 7 Resumen y revisión de limpieza | REQ-011 | PASA | 27 casillas en D:, la barra cuadra con la suma, revisión de 2 limpiezas, «Volver al resumen» conserva la selección |
| 8 Limpieza de la caché de npm | REQ-010, REQ-036 | PASA | 8,3 GB liberados; se ejecuta `node.exe` y nunca `cmd.exe`; queda en el historial. En una pasada previa la versión desconocida se aprobó en el diálogo nativo; en la final ya salió como herramienta aprobada |
| 9 Papelera | REQ-028, REQ-029 | PASA (simulación) | Papelera en simulación, sin borrar nada |
| 10 Ajustes (idioma, tema, unidades) | - | PASA | tema claro `rgb(233,236,234)`, oscuro `rgb(18,22,23)` |
| 11 Tarea programada con la app cerrada | REQ-069, REQ-072 | PASA | «solo escanear y avisar»: `LastTaskResult` 0, aviso en la app, tarea borrada; 0 tareas en el Programador |
| 12 Controles | - | PASA | recorrido de controles sin fallos |
| 13 Aspecto frente a las maquetas | REQ-054 | PASA (capturas) | `e2e/installed/visual.mjs`: 18 de 18 capturas reales en claro y oscuro, en `test-results/visual/` |

La parada de unos 22 a 26 s durante el escaneo (I1 de la revisión de conformidad) es la fase final de cálculo de lo liberable: el reloj sigue avanzando y la pantalla dice «Calculando lo que se puede liberar…». REQ-005 se cumple por los contadores y la pantalla; el porcentaje no avanza en esa fase.

Icono de la barra de tareas: comprobado en 3 arranques con capturas tras limpiar la caché de iconos de Windows. El cuadrado azul era el icono provisional antiguo, guardado en esa caché.

### B. Comprobaciones automáticas (`e2e/installed/final-checks.mjs`)

Resultado: 12 de 12 PASS (11 requisitos; REQ-059 se comprueba en la instalación y en el portable). Resumen en `test-results/final-checks/summary.md`.

| Punto | Requisitos | Estado | Cifra |
| --- | --- | --- | --- |
| Instalador por usuario sin UAC, `asInvoker` | REQ-036 | PASS | manifiesto `asInvoker` |
| Firmas y versión | REQ-044 | PASS | instalador y exe firmados con marca de tiempo, versión 0.1.0 |
| Instalación y DLL canario | REQ-059 | PASS | 0 ACE de escritura para otros; 0 DLL canario cargadas |
| Zip portable | REQ-079 | PASS | zip exacto, `data\` con DACL propia, 0 cambios fuera, firma igual a la del instalador |
| Toast registrado | REQ-069 | PASS | toast en la base de notificaciones |
| Escaneo de C: | REQ-040 | PASS | 38 s, mayor parada sin avance de 22 s |
| Memoria | REQ-041 | PASS | 173 MiB de Private Working Set |
| Capacidad de discos | REQ-011 | PASS | C: 302,0 GB, D: 696,3 GB y G: 155,3 GB |
| Sin red salvo lo permitido | REQ-048 | PASS | 0 conexiones no permitidas |
| Datos solo donde toca | REQ-049 | PASS | nada fuera de lo previsto |
| Sin autoarranque ni procesos residentes | REQ-072 | PASS | nada residente |
| Windows 10 22H2 o posterior, solo x64 | REQ-053 | NO COMPROBADO | no hay máquina con Windows 10 |

### C. Pruebas manuales que quedan para el usuario

No comprobadas por el agente: requieren hardware, administrador o reinicio, o la primera release.

| Prueba | Por qué queda pendiente | Estado |
| --- | --- | --- |
| Memoria USB real y arranque del portable desde FAT32 (REQ-001) | hardware | NO COMPROBADA |
| VHD con cuota de Papelera menor que el archivo: sale `NotRecycled` (REQ-028) | administrador | NO COMPROBADA |
| Bench en frío tras reiniciar (REQ-040) | reinicio | NO COMPROBADA |
| Portable con Procmon: sin escrituras en `HKCU\Software\Spacewise` (REQ-079) | herramienta externa | NO COMPROBADA |
| OneDrive «solo en línea»: no se descarga nada (REQ-010) | cuenta y datos del usuario | NO COMPROBADA |
| Windows 10 22H2 (REQ-053) | no hay máquina | NO COMPROBADA |
| Firma de producción (REQ-045) | Azure Artifact Signing sin configurar | NO COMPROBADA |
| Actualizador y publicación en GitHub Releases (REQ-046, REQ-052, REQ-058) | solo ocurre tras la primera release | NO COMPROBADA |
| Desinstalar: desaparece la carpeta `\Spacewise\` del Programador de tareas | cambia la instalación | NO COMPROBADA |

### D. Cierre de las puertas

Tabla `## Evidence` y `## Commands` al día, casillas de `## Quality checks` rellenadas, T39 marcada en `plan.md`. Las puertas `quality` y `conformance` (revisión con `personal-sdd-review`) y `memory` (nota con `session-memory`) las cierra la sesión principal.

## Nota: portable sin bloqueo por permisos ni por el volumen (2026-12-03)

Decisión del usuario del 2026-12-03: el portable no bloquea por permisos ni por el volumen desde donde se ejecuta; lo que exige NTFS es el disco que se escanea. Se quitó la comprobación de la carpeta del programa (antes bloqueaba en `D:\Herramientas\Spacewise`, en Descargas de este PC y en cualquier USB) y `data\` se protege como mejor esfuerzo (`tracing::warn` si no se puede). Siguen siendo error `data` como reparse point, como fichero o sin escritura. Las unidades que no son NTFS salen en la lista con «Formato no compatible (<formato>)», sin botón de escanear, y `start_scan` las rechaza con `Rejected`. Tests: `crates/cleaner/src/data_dir.rs` (carpeta abierta a todos arranca y `data\` queda protegida; `data\` con otro escritor arranca y se cierra) y `src-tauri/src/ipc/tests.rs` (un disco exFAT no se escanea).


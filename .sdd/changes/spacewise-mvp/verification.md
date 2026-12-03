# Verification: Spacewise: analizador y limpiador de disco para Windows

## Environment

- Revision:
- Relevant runtime and tool versions:

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | TBD | TBD | TBD |

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| TBD | TBD | TBD | TBD |

## Quality checks

- [ ] Project-native tests pass.
- [ ] Lint, formatting, type checking, and build checks pass where applicable.
- [ ] Secret scanning passes.
- [ ] No unrelated changes are present.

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

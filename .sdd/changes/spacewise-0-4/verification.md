# Verification: Spacewise 0.4: revisión de UX de toda la app

## Environment

- Revision: rama `feat/0.4-ux` sobre `d7d0ae9`, sin commit
- Relevant runtime and tool versions: Windows 11, Rust 1.100.1, Node 24.18.0, pnpm 11.17.0

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Una sola lista y una sola selección | pass | `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-002 | Grupos de la lista | pass | `src/features/cleanup/cleanup-flow.test.tsx`, `selection.test.ts` |
| REQ-003 | Una fila por regla y modo; lo de administrador, entero | pass | `src/features/cleanup/cleanup-flow.test.tsx`, `selection.test.ts`, `src-tauri/src/ipc/tests/clean/elevated.rs` |
| REQ-004 | Ningún botón apagado sin motivo; el foco entra en cada paso | pass | `src/features/cleanup/cleanup-flow.test.tsx`, `e2e/keyboard.spec.ts` |
| REQ-005 | Pantalla de confirmación con las dos cifras | pass | `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-006 | Herramienta sin permiso, aparte | pass | `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-007 | Lo técnico, tras «Detalles» | pass | `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-008 | Motor: Suma de los archivos igual a la cifra con enlaces duros, gemelos, nube y protegidos; 200.000 archivos en menos de 1 s. Interfaz: lista de archivos de cada fila | pass | `src-tauri/src/ipc/tests/clean/files.rs`, `src-tauri/src/ipc/plan_files.rs`, `crates/rules/tests/candidates.rs`, `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-009 | Motor: progreso por elemento. Interfaz: avance y «Detener» | pass | `src-tauri/src/ipc/tests/clean/gain.rs`, `crates/cleaner/tests/plan.rs`, `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-010 | Motor: espacio medido antes y después. Interfaz: espacio ganado medido | pass | `src-tauri/src/ipc/tests/clean/gain.rs`, `crates/cleaner/tests/plan.rs`, `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-011 | Los fallos primero, con motivo y reintento | pass | `src/features/cleanup/cleanup-flow.test.tsx`, `src/features/summary/summary.test.tsx` |
| REQ-012 | Motor: La Papelera se vacía solo en el disco elegido. Interfaz: Papelera del disco elegido | pass | `crates/cleaner/tests/plan.rs`, `crates/cleaner/tests/two_bins.rs` con dos discos virtuales reales (2026-12-14: uno vaciado, 2 MiB más libres; el otro intacto), `src/features/cleanup/cleanup-flow.test.tsx` |
| REQ-013 | Motor: Retirar un permiso impide ejecutar la herramienta aunque ya hubiera plan. Interfaz: lista de herramientas permitidas y retirada | pass | `crates/cleaner/tests/verify.rs`, `src/features/settings/SettingsScreen.test.tsx` |
| REQ-014 | Un clic elige; doble clic, Intro o «Entrar» bajan | pass | `src/features/explorer/Explorer.test.tsx`, `e2e/keyboard.spec.ts` |
| REQ-015 | Señalar cambia el relleno y atenúa el resto | pass | `src/features/explorer/Explorer.test.tsx` |
| REQ-016 | Transición con la geometría anterior retenida | pass | `src/features/explorer/Explorer.test.tsx`, `transition.test.ts`; fotogramas medidos en la app compilada (tabla de abajo) |
| REQ-017 | Foco de teclado propio | pass | `src/features/explorer/Explorer.test.tsx`; nombres accesibles comprobados en la app compilada |
| REQ-018 | Rótulos en arcos y mosaico | pass | `src/features/explorer/labels.test.ts` |
| REQ-019 | Claridad por nivel y hermano con 4,5:1; paleta con `validate_palette.js` | pass con nota | `src/features/explorer/color.test.ts`; la paleta y sus mezclas pasan en los dos temas, salvo el tercer nivel en claro (ver desviaciones) |
| REQ-020 | El centro sube un nivel | pass | `src/features/explorer/Explorer.test.tsx` |
| REQ-021 | Diferencia con el disco y carpeta con varias categorías | pass | `src/features/explorer/Explorer.test.tsx` |
| REQ-022 | Cuánto se puede recuperar | pass | `src/features/summary/summary.test.tsx` |
| REQ-023 | Análisis guardado | pass | `src/app/navigation.test.tsx`, `last-scan.test.tsx`, `src/features/summary/summary.test.tsx` |
| REQ-024 | Menú de análisis con administrador | pass | `src/features/summary/summary.test.tsx` |
| REQ-025 | Motor: Identificador por limpieza, registro de la 0.3.2 leído entero por días, páginas sin cortar limpiezas y mismas cifras de lo ya limpiado. Interfaz: Historial por limpiezas | pass | `src-tauri/src/ipc/tests/clean/history.rs`, `src-tauri/src/ipc/tests/history.rs`, `src/features/history/history.test.tsx`, `usage-history.test.tsx`, `src/app/navigation.test.tsx` |
| REQ-026 | Programar en Limpieza y Ajustes en tres grupos | pass | `src/app/navigation.test.tsx`, `SettingsScreen.test.tsx` |
| REQ-027 | Vocabulario y su comprobación | pass | `pnpm check:scripts` (todas las claves en los dos idiomas) |
| REQ-028 | Motor: La página del proveedor sale de una lista cerrada. Interfaz: pantalla de la nube | pass | `src-tauri/src/ipc/tests/cloud_map.rs`, `src/features/cloud/cloud-screen.test.tsx` |
| REQ-029 | Medida con la unidad real (abajo) y rechazo de toda limpieza sobre el mapa. Interfaz: mapa de la nube, solo para mirar | pass | `src-tauri/src/ipc/tests/cloud_map.rs` y la tabla de abajo, `src/features/cloud/cloud-screen.test.tsx` |
| REQ-030 | Versión, changelog, README y publicación | skip | Se hace al publicar (T23), que espera el visto bueno del usuario |
| REQ-031 | Motor: Limpiezas contenidas en otra | pass | `src-tauri/src/ipc/tests/clean/contained.rs` |

### Medida de la unidad de Google Drive (REQ-029)

2026-12-14, 11:03 (hora de Uruguay), con el recorrido de Spacewise (`spacewise-cli bench G:\\`): 2.149 entradas, 21,2 GB, 0,17 s.
Caché en `%LOCALAPPDATA%\Google\DriveFS`: 358,4 MB, de ellos 102,9 MB de contenido en 679 archivos.

| Tramo | Segundos | Crece la caché | Crece el contenido | Red recibida (todo el equipo) |
| --- | --- | --- | --- | --- |
| Reposo | 45 | 0 B | 0 B | 55,9 KB |
| Recorrido 1 | 5 | 0 B | 0 B | 11,8 KB |
| Después | 45 | 0 B | 0 B | 277,2 KB |
| Recorrido 2 | 5 | 0 B | 0 B | 38,0 KB |

Una medida anterior, a las 11:00, listando con .NET, dio lo mismo: 0 B de contenido nuevo. **Decisión: el mapa se ofrece**, porque
listar nombres y tamaños no descarga nada. Límite de la medida: una sola cuenta, en modo de transmisión y con la lista ya
sincronizada. El tamaño «en disco» que da la unidad es el de la nube, no lo que ocupa aquí: la pantalla muestra el tamaño lógico.

### App compilada (REQ-016 y recorrido)

`pnpm tauri build --no-bundle` y `pnpm e2e:installed`, 2026-12-14: copia portable con perfil de prueba, en un escritorio oculto.
Pasan los once pasos, con una limpieza real de archivos propios que se recogen al terminar.

| Vista | Piezas a la vez | Fotograma mediano | Fotogramas de más de 34 ms |
| --- | --- | --- | --- |
| Mosaico, disco real | 41 | 5,6 ms | Solo la primera animación tras abrir la app: uno de 78 a 121 ms |
| Anillos, disco real | 95 | 5,6 ms | ninguno |
| Mosaico, datos ampliados | 461 | 5,6 ms | ninguno |
| Anillos, datos ampliados | 1.124 | 6,0 ms | de 34 a 38 ms |

Ningún disco real da más de 400 piezas, porque lo pequeño se agrupa: las dos últimas filas repiten las carpetas en la respuesta del
motor. El perfil de la primera animación da unos 25 ms de código; el resto es la preparación del motor gráfico de WebView2.

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| test | 2026-12-14 | pass | `cargo test --workspace`: 1071 pasan, 0 fallan; `pnpm vitest run --maxWorkers=2`: 621 pasan |
| e2e | 2026-12-14 | pass | 18 pasan; incluye axe en todas las pantallas, dos idiomas y dos temas, y contraste forzado |
| lint | 2026-12-14 | pass | clippy con `-D warnings` y eslint, sin avisos |
| format | 2026-12-14 | pass | `cargo fmt --check` y `prettier --check .` |
| typecheck | 2026-12-14 | pass | `tsc -b --noEmit` |
| supply-chain | 2026-12-14 | pass | versiones exactas, claves de idioma, rutas personales y `cargo deny`; además `pnpm audit` sin avisos. Sin dependencias nuevas |
| build | 2026-12-14 | pass | `pnpm tauri build --no-bundle` |
| package | — | skip | Los instaladores se hacen al publicar (T23) |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes.
- [x] No unrelated changes are present.

## Deviations and residual risk

- Axe encontró tres defectos que las pruebas unitarias no veían, ya corregidos: el nombre del centro de los anillos no incluía lo
  que se lee en él, Programar saltaba un nivel de título y el gráfico de Historial se anunciaba como imagen con botones dentro.
- El panel de Explorar decía «Sobre todo» con la categoría propia de la carpeta, no con la que más ocupa dentro. Corregido y con prueba.
- `.duplicates-error` ponía tinta blanca sobre fondo claro y la prueba de CSS no lo miraba. Corregido.
- La app compilada mostró que una carpeta con algo en uso acababa en «No se limpió nada» aunque lo demás estuviera en la Papelera.
  Corregido: se mide lo que fue, se dice que fue solo una parte y se ofrece vaciar. La limpieza programada y
  `spacewise-cli clean` cuentan igual lo que fue (`a_folder_cleaned_in_part_counts_what_went`).
- REQ-016: la primera transición se paraba unos 110 ms porque la tarjeta gráfica preparaba entonces lo semitransparente (visto con una
  traza). Ahora se prepara al abrir el mapa: 25–30 ms como máximo en tres pasadas. El recorrido falla por encima de 50 ms.
- REQ-019: dos tonos del tercer nivel quedaban en gris; la mezcla se para en 0,1 de croma.
- REQ-021: el motor manda las categorías con un 1 % o más de cada carpeta, también de las que no se abren en la vista.
- La limpieza de temporales no filtra por antigüedad, igual que en la 0.3.
- Papelera con dos discos virtuales: hecha el 2026-12-14 con `e2e/two-bins/run.ps1`; los discos se quitaron solos.
- Narrador: no se ha escuchado. El recorrido de la app compilada comprueba en diez pantallas que todo lo que toma el foco tiene papel
  y nombre, y axe pasa en todas.
- Secretos: `gitleaks` sobre todo lo cambiado, sin hallazgos.
- Publicada la 0.4.0 el 2026-12-14 (PR 19, etiqueta `v0.4.0`). Con lo descargado: `SHA256SUMS`, firmas minisign y la de `latest.json`
  correctas, `test-portable.ps1 -RunApp` en verde y los 11 pasos de `e2e/installed/journey.mjs` con el `Spacewise.exe` publicado.
  Sin hacer: instalar el `setup.exe` y actualizar desde la 0.3.2.
- `test-portable.ps1` esperaba que la portable rechazara `clean --task`; desde REQ-100 no lo hace en un disco fijo. Corregido.

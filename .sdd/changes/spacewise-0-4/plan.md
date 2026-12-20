# Implementation plan: Spacewise 0.4: revisión de UX de toda la app

## Approach

Primero lo que falta en el motor, en comandos pequeños y sin relajar ninguna comprobación. Después la selección única en
el estado global, que es la raíz de casi todos los problemas de limpieza, y sobre ella el flujo de dos pasos. El explorador
va aparte: se pinta con referencias al SVG en vez de con estado por fotograma, conservando la geometría anterior hasta que
llegan los datos. Cada tarea de interfaz actualiza a la vez sus textos y sus recorridos de `e2e/`, porque el CI los ejecuta en
cada PR.

Todo en `feat/0.4-ux`, en cinco PR hacia `main`, cada uno con la suite en verde. Entre medias `main` no se publica.

| PR | Tareas |
| --- | --- |
| Motor | T24, T1 a T6 y T25, en ese orden |
| Limpieza | T7 a T10 |
| Explorar | T11 a T14 |
| Resumen, Historial, Ajustes y Nube | T15 a T19 |
| Textos, recorridos y entrega | T20 a T23 |

## Ordered tasks

- [x] T1 — Progreso y medida de la limpieza: observador opcional por elemento (índice, total, candidato) y espacio libre antes y después (REQ-009, REQ-010)
  - Files or modules: `crates/cleaner/src/engine.rs`, `src-tauri/src/ipc/clean.rs`, `src/ipc/types.ts`, `src/ipc/mock.ts`, contratos. La CLI (`crates/cli/src/clean.rs`, `scheduled.rs`) sigue igual, sin observador
  - Verification: `cargo test --workspace`; casos: todo a la Papelera, medida negativa, medida fallida y solo herramienta
  - Depends on: none
- [x] T2 — Papelera por disco: consultar tamaño sin diálogo y vaciar solo la de un disco (REQ-010, REQ-012)
  - Files or modules: `crates/cleaner/src/{ffi/mutex,recycle_bin,engine,oplog}.rs`, `src-tauri/src/ipc/clean.rs`, `src-tauri/src/native_confirm.rs`
  - Diseño: la raíz es un tipo que solo se construye desde un volumen enumerado, local y con Papelera, nunca vacío ni nulo, porque para Windows eso significa todos los discos. El número de serie se lee antes del diálogo y se comprueba con el mutex tomado. Se mide antes y después. El registro anota el disco
  - Verification: `cargo test --workspace`; casos: raíz vacía imposible, serie cambiada, unidad de red y de nube rechazadas; prueba real con dos discos virtuales, en la que el segundo queda intacto
  - Depends on: none
- [x] T3 — Permisos de herramientas: listar, retirar y guardar ruta y fecha (REQ-006, REQ-013)
  - Files or modules: `crates/cleaner/src/verify/approvals.rs`, `src-tauri/src/ipc/clean.rs`
  - Diseño: `approved-tools.txt` no cambia de formato y es el único que autoriza. Ruta y fecha van en otro fichero, solo informativo. Si el de permisos no se puede leer o pasa del límite, aprobar y retirar fallan con aviso en vez de reescribirlo
  - Verification: `cargo test --workspace`; ida y vuelta con el lector de la 0.3.2, fichero ilegible y fichero demasiado grande
  - Depends on: none
- [x] T4 — Lista de archivos de un elemento del plan, por tramos y con filtro de texto literal (REQ-008)
  - Files or modules: `crates/rules/src/estimate.rs`, `crates/scanner/src/tree.rs`, `src-tauri/src/ipc/read.rs`
  - Diseño: usa el mismo recorrido que calcula la cifra, no uno nuevo, y cada archivo lleva su aporte y su motivo si es 0. El comando recibe plan y elemento, nunca una ruta, y es asíncrono
  - Verification: `cargo test --workspace`; la suma coincide con la cifra con enlaces duros, nube, protegidos y anidados; prueba con umbral de 1 s y 200.000 archivos
  - Depends on: T24
- [x] T5 — De ruta del historial a carpeta del análisis cargado, e identificador de limpieza en el registro (REQ-025)
  - Files or modules: `crates/cleaner/src/{oplog,engine,manual}.rs`, `crates/cli`, `src-tauri/src/ipc/{history,cleaned,cloud,clean,elevated,manual}.rs`
  - Diseño: campo opcional `run_id` en cada línea, sin líneas de resumen nuevas, para que lo ya limpiado no se cuente dos veces. Las líneas antiguas, sin identificador, se agrupan por día, como ahora. La paginación va por limpiezas enteras
  - Verification: `cargo test --workspace`; registro de la 0.3.2 leído sin pérdidas, limpieza partida entre páginas y `get_cleaned_since` con las mismas cifras que antes
  - Depends on: none
- [x] T6 — Medida con la unidad de Google Drive y, según salga, recorrido de solo nombres y tamaños; enlace del proveedor desde lista cerrada (REQ-028, REQ-029)
  - Files or modules: `src-tauri/src/ipc/{read,scan,cloud,open}.rs`, `crates/scanner/src/walk.rs`
  - Diseño: hasta tener la medida se conserva el rechazo de `read.rs:334`. Si se ofrece, el árbol tiene un origen propio de solo lectura, sin candidatos, historial ni guardado, y no sustituye al análisis vivo
  - Verification: caché y red antes y después, anotadas en `verification.md`; prueba de que `build_preview`, `expert_recycle` y `run_free_up` rechazan ese origen
  - Depends on: none
- [x] T7 — Selección, plan, progreso y resultado en el estado global, atados a su disco y su análisis, y agrupados por regla y modo de limpiar (REQ-001, REQ-003)
  - Files or modules: `src/app/state.tsx`, `src/app/Shell.tsx`, `src/features/summary/SummaryScreen.tsx`, `src/features/cleanup/selection.ts` (nuevo), `e2e/`
  - Verification: `pnpm vitest run --maxWorkers=2`; casos: cambiar exclusiones con el plan hecho, cambiar de disco durante una limpieza, análisis nuevo
  - Depends on: T1
- [x] T8 — Paso «Elegir»: grupos, filas, pie, guías a mano y Papelera (REQ-002, REQ-003, REQ-004, REQ-012, REQ-031)
  - Files or modules: `src/features/cleanup/{CleanupView,CandidateTable,ElevatedGroup}.tsx`, `src/i18n`, `e2e/`
  - Verification: `pnpm vitest run --maxWorkers=2`; prueba de que la cifra se anuncia sin repetir la lista
  - Depends on: T2, T7, T24
- [x] T9 — Paso «Confirmar»: cifras, filas, permisos, detalles y lista de archivos (REQ-005, REQ-006, REQ-007, REQ-008)
  - Files or modules: `src/features/cleanup/ReviewScreen.tsx`, `review.css`, `src/i18n`
  - Verification: `pnpm vitest run --maxWorkers=2`
  - Depends on: T3, T4, T8
- [x] T10 — Progreso, «Detener», resultado medido, reintento y vaciado (REQ-009, REQ-010, REQ-011, REQ-012)
  - Files or modules: `src/features/cleanup/ResultsPanel.tsx`, `CleanupView.tsx`, `src/i18n`
  - Verification: `pnpm vitest run --maxWorkers=2`; limpieza real con datos de prueba
  - Depends on: T1, T2, T9
- [x] T11 — Enmiendas de diseño y tokens: duraciones, separación, rótulos y mezcla de color; validador de la paleta (REQ-018, REQ-019)
  - Files or modules: `design/{dataviz.md,DESIGN.md,tokens.json,palette.json}`, `src/styles/tokens.css`
  - Verification: `validate_palette.js` en los dos temas y `tokens-only.test.ts`
  - Depends on: none
- [x] T12 — Selección aparte de señalar y enfocar, panel fijo, doble clic, centro y teclado (REQ-014, REQ-015, REQ-017, REQ-020, REQ-021)
  - Files or modules: `src/features/explorer/Explorer.tsx`, `explorer.css`
  - Verification: `pnpm vitest run --maxWorkers=2`
  - Depends on: T11
- [x] T13 — Color por nivel y hermano, rótulos en arcos y mosaico, tramas y leyenda (REQ-018, REQ-019)
  - Files or modules: `src/features/explorer/{color.ts,labels.ts}` (nuevos), `layout.ts`, `Explorer.tsx`
  - Verification: `pnpm vitest run --maxWorkers=2`; capturas en los dos temas
  - Depends on: T12
- [x] T14 — Transición entre niveles en anillos y mosaico, con la geometría anterior retenida y tope medido (REQ-016)
  - Files or modules: `src/features/explorer/transition.ts` (nuevo), `Explorer.tsx`
  - Verification: vitest con reloj falso; medida de fotogramas en la app real
  - Depends on: T13
- [x] T15 — Resumen: recuperable, Papelera, acción principal y menú de análisis (REQ-001, REQ-012, REQ-022, REQ-023, REQ-024)
  - Files or modules: `src/features/summary/SummaryScreen.tsx`, `Recommendations.tsx`
  - Verification: `pnpm vitest run --maxWorkers=2`
  - Depends on: T8
- [x] T16 — Explorar y Limpieza con análisis guardado (REQ-023)
  - Files or modules: `src/app/Shell.tsx`, `src/features/cleanup/SavedScanNotice.tsx`
  - Verification: `pnpm vitest run --maxWorkers=2`
  - Depends on: T8, T12
- [x] T17 — Historial reordenado, un punto por día y enlaces al mapa (REQ-025)
  - Files or modules: `src/features/history`
  - Verification: `pnpm vitest run --maxWorkers=2`
  - Depends on: T5, T12
- [x] T18 — Programar en Limpieza, Ajustes en tres grupos y herramientas permitidas (REQ-013, REQ-026)
  - Files or modules: `src/features/settings`, `src/features/schedule`, `src/features/cleanup/CleanupView.tsx`
  - Verification: `pnpm vitest run --maxWorkers=2`
  - Depends on: T3, T8
- [x] T19 — Pantalla de la nube y, si la medida lo permite, su mapa (REQ-028, REQ-029)
  - Files or modules: `src/features/cloud`, `src/app/Shell.tsx`, `src/app/state.tsx`
  - Verification: `pnpm vitest run --maxWorkers=2`; unidad real
  - Depends on: T6, T12
- [x] T20 — Repaso final del vocabulario y su comprobación automática (REQ-027)
  - Files or modules: `src/i18n/{es,en}.json`, `scripts/check-i18n-keys.mjs`, `e2e/helpers.ts`
  - Verification: `pnpm check:scripts`; `pnpm playwright test --workers=1`
  - Depends on: T10, T14, T15, T16, T17, T18, T19
- [x] T21 — Recorridos sobre la app instalada al día (REQ-004, REQ-014, REQ-016)
  - Files or modules: `e2e/installed/`
  - Verification: `pnpm e2e:installed`
  - Depends on: T20
- [x] T22 — Auditoría de interfaz con Impeccable, repaso de seguridad de lo cambiado desde T25 y prueba con Narrador (REQ-004, REQ-017)
  - Files or modules: `.sdd/changes/spacewise-0-4/review.md`
  - Verification: sin hallazgos graves abiertos
  - Depends on: T21, T25
- [x] T23 — Versión 0.4.0, changelog, README, capturas, publicación y comprobación de lo publicado (REQ-030)
  - Files or modules: `CHANGELOG.md`, `README*.md`, `docs/`, manifiestos
  - Verification: descarga, sumas, firmas e instalación; nota de Socket del proyecto
  - Depends on: T22
- [x] T24 — Limpiezas contenidas en otra: una sola vez en las cifras y en la ejecución, resuelto al crear el plan (REQ-031)
  - Files or modules: `src-tauri/src/ipc/clean.rs`, `crates/cleaner/src/plan.rs`, `src/ipc/types.ts`, contratos
  - Diseño: solo absorbe una limpieza de carpeta que entra en el plan. Con una herramienta por fuera, lo de dentro va antes que ella y se descuenta de su cifra. La respuesta dice qué quedó dentro de qué
  - Verification: `cargo test --workspace`; casos: solo la de dentro, solo la de fuera, las dos, tres niveles, y herramienta por fuera con permiso, sin él y no instalada
  - Depends on: none
- [x] T25 — Revisión de seguridad independiente del motor antes de mezclar el primer PR (REQ-012, REQ-013, REQ-029)
  - Files or modules: `.sdd/changes/spacewise-0-4/review.md`
  - Verification: sin hallazgos graves abiertos en T1 a T6 y T24
  - Depends on: T1, T2, T3, T4, T5, T6, T24

## Risks and mitigations

| Riesgo | Mitigación |
| --- | --- |
| Vaciar la Papelera equivocada | Letra validada en el motor, confirmación nativa que nombra el disco y prueba con un disco virtual antes de usarlo en uno real |
| Limpiar con una selección vieja al hacerla global | El plan se crea al pulsar «Continuar»; un análisis nuevo vacía la selección; el motor sigue rechazando lo que no casa |
| Un permiso retirado que sigue valiendo | El motor lee los permisos al ejecutar, no al crear el plan |
| Recorrer la nube provoca descargas | T6 mide antes y, en la duda, no se ofrece |
| Transición lenta con muchas piezas | Tope medido en la app real y fundido por encima |
| Textos fijos en los recorridos | Cada tarea de interfaz cambia los suyos; los de la app instalada, en T21 |
| Cifras dobles o fallos falsos con limpiezas anidadas | T24 lo resuelve en el plan, antes de tocar la interfaz |

## Verification strategy

- Por tarea, sus pruebas. Por PR, `test`, `e2e`, `lint`, `format`, `typecheck` y `supply-chain` de `.sdd/project.json`, de uno en uno.
- Las limpiezas reales, con datos de prueba, nunca con los del usuario.
- Capturas a 1100×720 en los dos temas y en los dos idiomas.

## Rollback

- Cada PR se puede revertir por separado; el de Limpieza arrastra a los posteriores que dependen de T7.
- El fichero de permisos no cambia de formato, así que la 0.3.2 lo sigue leyendo.

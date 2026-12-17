# Handoff: Spacewise 0.4.1 — todo lo que el dueño encontró probando la 0.4.0

## Objetivo de la sesión (del dueño, 2026-12-17)

Corregir **todos** los problemas detectados y los que aparezcan por el camino, sin dejar ninguno
conocido; luego subir los cambios al repo, abrir PR y sacar una versión nueva. Antes de publicar:
probar el recorrido completo en la app instalada (escritorio oculto, CDP, capturas), con los MCP de
uvx abiertos, como los usa el dueño. Nunca decir «funciona» sin haberlo visto funcionar ahí.

Documentar aquí cada avance, para no perder el hilo si se compacta la conversación.

## Estado por problema

Leyenda: HECHO (código + prueba en verde), EN CURSO, PENDIENTE, AGENTE (delegado).

### Limpieza

1. HECHO — Pasos a mano con botón «Copiar» sobre prosa (Toolbox, menús de JetBrains). Campos nuevos
   `steps_es`/`steps_en` en `Rule` (`crates/rules/src/model.rs`), validación de guías, seed
   reescrito; UI con componente `ByHand` (`src/features/cleanup/parts.tsx`) en ChooseScreen y
   ReviewScreen. Pruebas: `crates/rules/tests/seed.rs` (seed_commands_paste_in_powershell,
   seed_rule_targets, a_guide_needs_something_to_show...).
2. HECHO — Línea copiada que no funciona en PowerShell (NuGet sin `&`; pip con
   `SPACEWISE_PIP_SITE`). `manual_line` en `LaunchPlan`/`PlannedCommand`/`PreviewCommandDto`
   (`crates/cleaner/src/command.rs`, fn `manual_line`). Pruebas en `crates/cleaner/tests/command.rs`
   (npm y pip). FALTA: comprobar con el parser de PowerShell real en la verificación final.
3. HECHO — Tarjetas que mezclan o cuentan de más: Playwright partido en navegadores + perfiles del
   MCP (`playwright-mcp-profiles`), Hugging Face por modelo (`models--*`), JetBrains Toolbox solo
   `cache\backup` y `cache\download` (nunca IDE instalados), cachés JetBrains a Papelera, cargo sin
   rustup. Seed: `docs/rules/disk-rules-seed.json` (48 reglas).
4. HECHO — Revisión que parece manual: sin «Copiar» en lo que ejecuta la app
   («Lo ejecuta Spacewise al confirmar», clave `cleanup.confirm.appRuns`), cifras reordenadas
   («Se libera al confirmar» primero, Papelera aparte). Pruebas en cleanup-flow (línea pegable sin «Copiar»).
5. HECHO (falta compilar en la app instalada) — Aviso de borrado definitivo: botón activo sin la
   casilla → «Cancelaste». Callback `gate_primary` en `src-tauri/src/ffi/dialogs.rs` apaga el botón
   hasta marcar la casilla.
6. HECHO — uv se cuelga esperando el candado de los `uvx` de los MCP. `Watch` en
   `crates/cleaner/src/ffi/process.rs`; marcas en `LOCK_WAIT_MARKERS` con el mensaje REAL de uv
   («Cache is currently in-use, waiting for other uv processes to finish»), gracia 10 s →
   `CommandError::InUse` → token `command_not_run:tool_in_use` con texto propio. Pruebas con
   `--fake-lock` y `--fake-lock-brief`.
7. HECHO — «Detener» no cortaba la herramienta. `RunExpectation.cancel` (CancelToken) → la espera
   mira la bandera cada 200 ms y mata el job → `CommandError::Cancelled`. Prueba
   `stopping_the_cleanup_ends_the_running_tool_at_once`. Texto `cleanup.run.stopText` actualizado.
8. HECHO — Lista en vivo y cifras exactas por paso. Motor: `FreeMeter` + `ItemReport.disk_freed`
   + `ItemStart.previous` (prueba en `crates/cleaner/tests/plan.rs`). App: `CleanItemDto.disk_freed`,
   `bin_overflowed`, `CleanupProgressEvent.finished`. UI: `src/features/cleanup/RunFeed.tsx`,
   `RunningScreen.tsx`, `results-model.ts` (cifra exacta en lugar de «hasta»), CSS en `feed.css`.
   Pruebas «0.4.1: mientras limpia…» y «…cifra medida, no hasta» en cleanup-flow.
9. HECHO — Lo que va «a la Papelera» y no cabe. ANTES: `RecycleBin::capacity` lee `MaxCapacity`
   del volumen (`crates/cleaner/src/ffi/recycle_probe.rs::recycle_bin_capacity`) →
   `RecycleBinDto.capacity`; la revisión avisa (`cleanup.confirm.binTooBig`/`binPurge`) y ofrece
   «Borrar para siempre en vez de…» (pasa por la confirmación de borrado definitivo). DESPUÉS:
   `ItemReport::bin_overflowed`, la lista en vivo y el resultado (`cleanup.done.overflowed`,
   `rowOverflowed`). Pruebas en `cleanup-flow.test.tsx`. FALTA: ver `MaxCapacity` real en la app.
10. HECHO — Vaciar la Papelera: bloque `role=status aria-busy` con barra animada y
    `cleanup.bin.workingText` en `BinMessage` (`RecycleBin.tsx`); al acabar, cuánto quedó libre.
    Prueba en `cleanup-flow.test.tsx`.
11. HECHO — La pantalla de resultado no decía de qué disco es: `cleanup.done.driveOf` en
    `ResultsPanel.tsx` (las dos pantallas).
23. HECHO — Avisar ANTES, en la pantalla de elegir, de lo que la app no puede ejecutar (pedido
    expreso del dueño: marcó 50 GB y al continuar solo eran 2,2). `src/features/cleanup/useToolCheck.ts`
    arma una vista previa solo con las limpiezas por comando al cargar las recomendaciones; cada fila
    dice «Spacewise lo limpia solo con X, verificado» / falta permiso (con «Dar permiso» ahí mismo) /
    no fiable / bloqueada / no instalada, con el motivo. Lo que no se puede ejecutar queda sin casilla,
    tachado y fuera de la cifra, con una nota en el pie. «Continuar» espera a la comprobación. Pruebas
    reescritas en `cleanup-flow.test.tsx` (REQ-006 de 0.4: permiso, no fiable, no instalada).

### Navegación y discos

12. AGENTE (HECHO) — Cambiar de disco reseteaba la vista: `src/app/state.tsx` conserva la vista.
    Pruebas: `src/app/drive-switch.test.tsx`.
13. PENDIENTE — Cambiar de disco cancela el análisis del otro: el agente NO lo reprodujo con el mock
    (el backend admite un análisis a la vez y no cancela al cambiar). Probarlo en la app real.
14. AGENTE (HECHO) — Con Google Drive elegido, «VER» saltaba a D:. Ahora esas vistas se
    desactivan (`src/app/Shell.tsx`).
15. AGENTE (HECHO, falta ver en la app real) — Google Drive: el recorrido cuenta bien (625 MiB de
    archivos con tamaño real); los 235,7 GB «usados» son la cuota de la cuenta que Drive da a Windows.
    `CloudScreen.tsx` enseña «Archivos que enseña la unidad», «Usado según Windows» y «Descargado en
    este equipo», y explica la diferencia (podría ser Gmail, Fotos, copias, papelera).
16. AGENTE (HECHO, sin hardware) — USB/externos: `scannable()` exigía NTFS también en extraíbles; ahora
    un extraíble se analiza en cualquier formato (análisis como administrador solo con NTFS,
    `has_mft`). Protecciones de borrado sin cambios: extraíble sin Papelera → todo informativo.
    Cambia la decisión del 2026-12-03 («solo NTFS») para los extraíbles: actualizar la nota del vault.
17. AGENTE (HECHO, sin ver en la app real) — Explorar: el umbral de «pequeño» usaba el 1 % del
    disco (9,3 GiB en 1 TB > Roaming entero). Ahora `max(0,5 % carpeta, min(1 % disco, 2 % carpeta),
    64 MiB)` en `crates/scanner/src/prune.rs`; `get_node(..., small)` lista lo agrupado (hasta 200) y
    `src/features/explorer/SmallItems.tsx` lo abre (Escape / «Volver al mapa»). Pruebas en
    `tree_model.rs`, `prune.rs`, `Explorer.test.tsx`.

### Diseño y textos

18. AGENTE (HECHO) — Diseño adaptable: tokens `--size-page-max`, `--size-measure`, puntos de corte
    1100/1400/1800; 2-3 columnas en Limpieza, Historial, Programadas, Nube, Ajustes, Duplicados.
    Capturas antes/después en el scratchpad (`antes\`, `despues\`). FALTA verlo en la app real.
19. AGENTE (HECHO, sin probar en la app real) — Barra de título: doble clic (faltaba el permiso
    `core:window:allow-internal-toggle-maximize`), menú de sistema con clic derecho y Alt+Espacio
    (`src-tauri/src/ffi/system_menu.rs`, evento `titlebar-system-menu`, permiso `core:event:allow-emit`).
    Snap Layouts no (Tauri no da `WM_NCHITTEST`). Probar en la app real: doble clic, clic derecho,
    Alt+Espacio, arrastrar desde maximizada. Revisar en seguridad que `allow-emit` no abra nada más.
20. AGENTE (HECHO) — `StateMessage kind="loading"`: icono que gira + barra indeterminada, pulso con
    «reducir animaciones»; carga de discos y herramientas permitidas también.
21. HECHO — Revisión completa de textos es/en (agente de solo lectura + aplicada por clave):
    «Se podrían liberar», nube = «espacio en este equipo», Docker sin promesa falsa, programadas con
    herramientas externas, «No se borró nada» uniforme, computadoras/Enter/en promedio, singular de
    tareas obsoletas, comillas inglesas en en.json, misma voz (sin «No encontré»). Pruebas ajustadas.

### Del camino

22. HECHO — Renombrar la clave `in_use` cambió por error `cleanup.elevated.result.in_use`;
    restaurada.
24. HECHO — Tras el agente: lista cerrada de permisos del test de capability actualizada;
    `feed.css` con `--stroke-rule` en vez de `1px`; clippy `large_enum_variant` en `Preview` (allow
    con motivo); pruebas `gain::*` ajustadas a la medición por elemento (`free_around`).

## Comprobaciones hechas

- `cargo test -p spacewise-rules`: verde.
- `cargo test -p spacewise-cleaner`: verde (incluye uv falso con candado y Detener).
- `cargo test -p spacewise-app contract` (con `SPACEWISE_UPDATE_CONTRACT=1`): verde, fixtures en
  `src/ipc/__contract__/` regenerados.
- `cargo clippy --workspace --all-targets -D warnings`: verde. `cargo test -p spacewise-app`: 290/290.
- vitest `cleanup-flow`: 42/42 (aviso previo, Papelera, vaciado). tsc: verde.
- `uv cache prune` real con los MCP abiertos: espera indefinidamente con el mensaje de arriba
  (comprobado a las 16:58 hora de Uruguay).

## Próximo paso

Terminar 4, 8 y 9 con sus pruebas vitest (4 y 8 ya tienen las de 0.4.1 en cleanup-flow); luego 10, 13, 15, 16, 17 y la revisión de textos; integrar
lo de los agentes; suite completa; build e instalación; recorrido completo por CDP; PR y versión.

## Cierre (2026-12-17)

- Revisión de seguridad y dos jueces de resultado hechos; todos sus hallazgos arreglados (ver `review.md`).
- Batería completa, e2e 18/18 y recorrido real 13/13 en verde (`verification.md`).
- Puertas spec, plan, quality, conformance y memory aprobadas. Siguiente: rama, commit, PR, CI y release v0.4.1.

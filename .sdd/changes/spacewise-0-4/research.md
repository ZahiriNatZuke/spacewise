# Research: Spacewise 0.4: revisión de UX de toda la app

Fuentes: `ux-critica.md` (20 hallazgos), `referencias-graficos.md`, maquetas aprobadas en `design/mockups/v04/` y dos
lecturas del código del 2026-12-14 sobre la rama `feat/0.4-ux` con la 0.3.2 dentro. Nada se ejecutó para esta
investigación: lo que sigue está leído en el código.

## Current behavior

- **Dos selecciones de limpieza.** Resumen usa `state.picked` (`src/features/summary/SummaryScreen.tsx:267`) y Limpieza un
  `useState` propio (`src/features/cleanup/CleanupView.tsx:128`). Si se entra por el menú, la de Resumen se ignora. El plan, el
  resultado, los destinos y las aprobaciones son locales: se pierden al cambiar de pantalla, porque `Shell.tsx:353-460`
  desmonta la vista anterior.
- **El bloqueo por herramientas es de la interfaz.** `ReviewScreen.tsx:171-174` exige que no quede nada pendiente.
  `run_cleanup` ya acepta ejecutar solo una parte del plan (`crates/cleaner/src/engine.rs:285`), así que no hay que rehacerlo.
- **Candidatos por ruta, no por regla** (`crates/rules/src/candidates.rs:29`). Traen `regenerates`, riesgo, nombre, qué se pierde
  y número de archivos (`src/ipc/types.ts:183-220`).
- **Los archivos de un candidato no se pueden listar.** `get_node` agrupa lo pequeño en «otros».
- **La limpieza no emite progreso.** `run_cleanup` devuelve al final. `cancel_cleanup` existe y es cooperativo: termina lo que
  está a medias y deja el resto como `not_started` (`engine.rs:292-321`).
- **Lo liberado es estimado** y lo que limpia una herramienta no se conoce (`src-tauri/src/ipc/cleaned.rs:26-30`).
- **La Papelera se consulta y se vacía para todos los discos a la vez** (`crates/cleaner/src/ffi/mutex.rs`, ruta nula). Solo se ofrece
  tras una limpieza.
- **Las aprobaciones de herramientas no caducan ni se pueden ver o retirar** (`crates/cleaner/src/verify/approvals.rs`).
- **Un análisis guardado no permite limpiar** (`require_live_scan`, `src-tauri/src/ipc/clean.rs:463`). Es una protección y se conserva.
- **Explorador.** Un clic entra (`Explorer.tsx:442`). Al navegar, `datum` pasa a `null` mientras llega `getNode` y el SVG se desmonta
  (`:273`, `:798-803`): ese es el salto que se ve. Los anillos no tienen rótulos y el centro no responde.
- **Historial.** Primero la evolución y después las limpiezas (`HistoryScreen.tsx:122`). Los cambios de carpeta traen ruta, no
  `node_id` (`src-tauri/src/ipc/history.rs:32-37`).
- **Nube.** La unidad virtual no se recorre, porque listarla podría provocar descargas (`src-tauri/src/ipc/read.rs:334`, REQ-087).
  `get_cloud_storage` ya da lo que ocupa cada proveedor en el equipo.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `src/app/state.tsx`, `Shell.tsx` | Estado y cambio de pantalla | Una sola selección y plan que sobreviven al cambio de vista | `state.tsx:56-100` |
| `src/features/cleanup` | Lista, revisión y resultado | Se rehace el flujo de dos pasos | `CleanupView.tsx`, `ReviewScreen.tsx`, `ResultsPanel.tsx` |
| `src/features/summary` | Informe y segunda lista | Pierde la lista; gana la cifra recuperable | `SummaryScreen.tsx:640` |
| `src/features/explorer` | Mosaico y anillos | Selección, transición, rótulos, centro y foco | `Explorer.tsx`, `layout.ts`, `explorer.css` |
| `src/features/history`, `settings`, `schedule`, `cloud` | Pantallas secundarias | Reordenar y mover | `HistoryScreen.tsx:122`, `SettingsScreen.tsx:345` |
| `crates/cleaner`, `src-tauri/src/ipc/clean.rs` | Motor de limpieza | Progreso, medida, Papelera por disco, permisos | `engine.rs`, `mutex.rs`, `approvals.rs` |
| `src-tauri/src/ipc/read.rs`, `history.rs` | Lectura | Lista de archivos y ruta a nodo | `read.rs:446`, `history.rs:32` |
| `src/i18n` | 782 claves por idioma | Vocabulario único en español e inglés | `scripts/check-i18n-keys.mjs` |
| `e2e/`, `e2e/installed/` | Recorridos con textos fijos | Se actualizan con cada cambio de texto | `e2e/helpers.ts:41-70`, `run-v2.mjs`, `visual.mjs` |
| `design/` | Reglas visuales | Enmiendas a `dataviz.md`, `DESIGN.md` y tokens | ver «Existing conventions» |

## Existing conventions

- La interfaz manda ids, nunca rutas. Todo comando nuevo sigue esa regla.
- `src/styles/tokens-only.test.ts` prohíbe colores y medidas literales fuera de `tokens.css`, que se copia a mano desde
  `design/tokens.json`.
- El amarillo es solo para actuar y no entra en los gráficos (`DESIGN.md:178, 208`); un solo botón primario por vista (`:256`).
- Choques con lo aprobado, que se resuelven enmendando el diseño: cambio de nivel de 240 ms (`DESIGN.md:276`), separación de
  2 px (`dataviz.md:60`), «nunca un número en cada arco» (`dataviz.md:62`; la regla de 56 y 110 px la respeta) y «sin cambiar el
  tono por nivel» (`DESIGN.md:294`).

## Dependencies and integrations

- Ninguna dependencia nueva: `d3-hierarchy` ya calcula la geometría y la interpolación es código propio.
- API de Windows que cambian de uso: `SHQueryRecycleBinW` y `SHEmptyRecycleBinW` con la raíz de un disco en vez de nula.

## Risks and unknowns

- **Sin comprobar:** si enumerar la unidad de Google Drive provoca descargas. Hay que medirlo antes de ofrecer un mapa.
- **Sin comprobar:** fluidez de la transición con más de 400 piezas en la app real.
- **Sin comprobar:** contraste y daltonismo de la paleta con los tonos mezclados. En la maqueta los rótulos quedan en 4,5:1 o
  más, pero falta pasar el validador de la paleta.
- La medida de espacio libre incluye lo que otros programas escriban mientras se limpia.
- Los renombres rompen los recorridos de `e2e/installed`, que fijan textos.

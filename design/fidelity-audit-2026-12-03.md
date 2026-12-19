# Auditoría de fidelidad al diseño aprobado — 2026-12-03

Hecha el 2026-12-03 a las 10:22 (hora de Uruguay). Solo lectura: no se tocó código.

- **Commit capturado**: `45d812b` (al empezar era `d997d91`), con el árbol de trabajo sucio porque otros
  agentes estaban editando a la vez. La pantalla de escaneo ya sale rehecha (barra en vivo y «Lo más grande hasta
  ahora») porque ese agente dejó cambios sin confirmar.
- **Cómo se capturó**: `pnpm exec vite --port 5199` con el cliente simulado (`src/ipc/mock.ts`), Chromium de
  Playwright a 1280×800, en español, claro y oscuro, con «reducir animaciones». Se lanzó con el cerrojo `pesado.sh`.
  Los scripts son `capture.mjs` y `capture2.mjs`, en la carpeta temporal de la sesión.
- **Capturas de la app**: carpeta temporal local de la sesión (fuera del repo).
  (60 PNG, `NN-estado-{claro,oscuro}.png`). En este informe se citan como `cap:NN-…`.
- **Referencia**: maquetas `design/mockups/*.html` (estados `?estado=escaneo`, `?estado=confirmar`,
  `?vista=anillos`, `?ruta=…`, `?sel=…`, `?tema=…`), capturas `design/screens/*.png` y `design/DESIGN.md`. Se
  citan como `maq:` y `DESIGN.md:línea`.
- **Datos del simulador**: con ellos todas las categorías pesan lo mismo (100,3 GB) y no hay ningún candidato
  que admita borrado definitivo (`seguro` + se regenera + sin comando + `permanent_delete_allowed`). Por eso el
  selector «Papelera / Para siempre» y el diálogo de borrado definitivo **no se pudieron ver en vivo**: esos dos
  puntos se revisaron en el código.

Gravedad: **falta** (el diseño lo tiene y la app no) · **simplificado** (existe pero recortado) · **difiere** (está
hecho de otra manera) · **menor** (detalle). En la columna «Extra» va lo que la app tiene y el diseño no.

## Recuento

| Gravedad | N.º |
|---|---|
| Falta | 15 |
| Simplificado | 9 |
| Difiere | 15 |
| Menor | 10 |
| **Total** | **49** |

Aparte quedan: la pantalla de escaneo (otro agente la está rehaciendo; en la sección E solo se anota lo que
sigue faltando) y 2 puntos que no se pudieron comprobar con el simulador.

La revisión T37 («sin hallazgos materiales») **no se sostiene**: al menos 15 elementos del diseño no existen en
la app, y tres de ellos son gestos propios de la dirección: la animación de estiba, la barra de acción del
resumen y el Historial.

---

## 1. Marco: riel, barra de título y cabecera de pantalla

Referencia: `maq: resumen.html` + `shell.js:47-85`, `screens/resumen-claro.png`; app: `cap:04-resumen-escaneado-*`.

| # | Elemento | Diseño | App | Gravedad | Dónde se arregla |
|---|---|---|---|---|---|
| R1 | **Historial** en «Ver» | Resumen / Explorar / Limpieza / **Historial** con icono de reloj (`shell.js:13,52`). «Cada limpieza queda en el Historial» (`limpieza.html:163`) | No existe. El registro de operaciones solo se ve con «Ver registro» dentro de Limpieza, y en crudo (ver L2) | **falta** | `src/app/state.tsx` (`VIEWS`), `src/app/Shell.tsx` (`VIEW_ICON`, `VIEW_LABEL`, atajo Alt+N), nueva `src/features/history/` que aproveche `src/features/cleanup/OplogPanel.tsx`. Ojo: «historial y crecimiento **entre escaneos**» es de fase 3 (spec, Non-goals), así que el Historial del MVP es el de **limpiezas** (registro de operaciones). Nota: `DESIGN.md:237` solo nombra las tres primeras secciones; la maqueta aprobada manda **Resuelto (2026-12-03): Historial en el riel (Alt+4, Ajustes pasa a Alt+5) y pantalla `src/features/history/` con el registro legible; `OplogPanel` y el «Ver registro» de Limpieza se quitaron.** |
| R2 | Nombre del disco | «Windows (C:)», «Datos (D:)»: etiqueta del volumen y letra | «C:», «D:» | difiere | Backend: `DriveDto` no trae etiqueta (`src/ipc/types.ts:50`); hay que añadir `label` en `src-tauri/src/ipc/*` y el contrato. Luego `Shell.tsx:187`, `SummaryScreen.tsx:94`, cabecera de `ReviewScreen.tsx` |
| R3 | Minibarra del disco en el riel | Tras escanear, la minibarra de 6 px va **por categorías** (`shell.js:48`) | Siempre monocroma (uso total) | simplificado | `Shell.tsx:195-201` + guardar los segmentos del último escaneo en `state.tsx` **Resuelto (2026-12-03): la minibarra del disco elegido va por categorías tras escanear (`Shell.tsx`); los demás discos siguen en monocromo porque solo hay un escaneo en el estado.** **Revertido (2026-12-18): fuera de Resumen no hay leyenda y los colores no se entendían; la minibarra vuelve a un solo color.** |
| R4 | Título de pantalla | El h1 es el **disco** («Windows (C:)», Display 26 px) o la tarea («Revisar limpieza»). En Explorar no hay título: arriba van las migas y el control Mosaico/Anillos | Encima de todo hay un h1 genérico («Resumen», «Explorar», «Limpieza») y el disco baja a h2. En Explorar se pierden ~50 px de alto | difiere | `Shell.tsx:223-228` (`screen-head`), `SummaryScreen.tsx:92-111`, `Explorer.tsx` (barra de migas) **Resuelto (2026-12-03): el h1 de Resumen, Explorar y Limpieza queda solo para lectores de pantalla. Falta que el Resumen use el nombre del disco (R2) y las migas de Explorar (lote Explorar).** |
| R5 | Casilla marcable | 18 px, trazo de 1,5 px, rellena en tinta con check blanco (`DESIGN.md:273`, `maq: .chk`) | Casilla nativa del navegador, azul de sistema (`cap:10-limpieza-lista-claro`, `cap:16-ajustes-claro`) | difiere | `src/styles/global.css` (estilo global de `input[type=checkbox]`) **Resuelto (2026-12-03): casilla propia global en `global.css` (tokens `--size-check*`).** |
| R6 | Pie del riel | «Sin conexión a internet. Nada sale de este equipo.» | «Solo se conecta a internet para buscar actualizaciones…» | menor (justificado por REQ-052) | — |

## 2. Resumen, ya escaneado

Referencia: `maq: resumen.html:85-145`, `screens/resumen-{claro,oscuro}.png`; app:
`cap:04-resumen-escaneado-*`, `cap:04b-…-completo-*`, `cap:05-resumen-fila-abierta-*`.

| # | Elemento | Diseño | App | Gravedad | Dónde se arregla |
|---|---|---|---|---|---|
| S1 | **Barra de acción anclada** abajo | «55,2 GB seleccionados en 4 limpiezas · todo va a la Papelera…» y el botón primario amarillo «Revisar limpieza 55,2 GB» (`resumen.html:142-145`; `DESIGN.md:237`, «barra de acción anclada abajo») | No existe. El Resumen no tiene **ninguna** acción primaria y para limpiar hay que ir a Limpieza | **falta** | `src/features/summary/SummaryScreen.tsx`, `Recommendations.tsx`, `summary.css`; se puede reutilizar la barra de `CleanupView.tsx` **Resuelto (2026-12-03): barra anclada abajo con lo marcado y el botón amarillo «Revisar limpieza», que abre la revisión con esa selección (`SummaryScreen.tsx`, `state.tsx` `reviewIds`, `CleanupView.tsx`).** |
| S2 | Casillas en las recomendaciones | Cada fila lleva casilla, marcada según `preselected` | Sin casillas: «aquí solo se informa» (`Recommendations.tsx:6-8`) | **falta** | `Recommendations.tsx` (pasar `renderSelect` a `CandidateTable`) + selección compartida en `state.tsx` (`queued`) **Resuelto (2026-12-03): casillas en las filas ejecutables, marcadas según la preselección y guardadas en `state.picked`.** |
| S3 | Marca de categoría de la fila | Barra de 4×22 px con el **color de la categoría** (`DESIGN.md:264`) | Gris en todas las filas, en Resumen, Limpieza y Revisar (`cap:04`, `cap:10`, `cap:11`) | **falta** | Backend: `CandidateDto` no trae `category` (`src/ipc/types.ts:116-138`); añadirlo en `src-tauri` y en el contrato. Luego `src/features/cleanup/CandidateTable.tsx:97` (`cand-sw` con `data-category`) y `ReviewScreen.tsx` |
| S4 | Segunda línea de la fila | Descripción corta de la regla («Paquetes de Python descargados por uv»). La ruta va en el detalle, en «Dónde está» | Muestra la ruta (`CandidateTable.tsx:103`) | difiere | `CandidateTable.tsx` + descripción corta en el seed o el DTO (`docs/rules/disk-rules-seed.json` tiene `loss_*`, pero no descripción) |
| S5 | **Fila protegida** en el manifiesto | «Carpeta de Windows · 24 GB · Protegida», con candado, rayado y sin casilla (`resumen.html:130-137`) | No aparece. `CandidateTable` sabe pintar `protected`, pero las recomendaciones no traen zonas protegidas | **falta** | `SummaryScreen.tsx`/`Recommendations.tsx` (añadir las zonas protegidas medidas, del árbol o del backend) |
| S6 | Metadatos del disco | «SSD NVMe · NTFS / Analizado hoy a las 11:52, en 38 s / 1 204 377 archivos» | «Disco fijo / 120 GB libres de 476 GB» | simplificado | `SummaryScreen.tsx:97-110`; hora, duración y n.º de archivos salen del último `ProgressEvent` (`elapsed_ms`, `entries`). Tipo de medio y sistema de archivos piden cambio en `DriveDto` (backend) **Resuelto (2026-12-03): cabecera «Windows (C:)», «SSD NVMe · NTFS» y, tras analizar, «Analizado hoy a las 11:52, en 38 s / 600 archivos» (datos de `FinishedEvent` guardados en `state.scanStats`).** |
| S7 | Botón tras escanear | «Volver a analizar» con icono de recarga | «Escanear este disco», sin icono | difiere | `SummaryScreen.tsx:122` + i18n **Resuelto (2026-12-03): «Volver a analizar» con icono de recarga.** |
| S8 | Leyenda | **10 entradas siempre**; una categoría vacía sale con «0 B» (`DESIGN.md:261,282`) | Oculta las categorías vacías (`StowBar.tsx:76`, `shown = …bytes > 0`); con los datos del simulador salen 6 de 10 y falta «Sistema y no contabilizado» rayado | difiere | `src/features/summary/StowBar.tsx:76,141` **Resuelto (2026-12-03): la leyenda trae las diez categorías, las vacías con «0 B».** |
| S9 | Porcentaje en la leyenda | Muestra, nombre, tamaño **y porcentaje** (`DESIGN.md:261`) | El porcentaje solo está en el `title` | simplificado | `StowBar.tsx:153-155` **Resuelto (2026-12-03): la leyenda muestra el porcentaje.** |
| S10 | **Animación de estiba** | Al terminar el escaneo, los segmentos entran de izquierda a derecha (`scaleX`, 420 ms, `cubic-bezier(0.22,1,0.36,1)`, 30 ms de desfase por segmento, costillas al final; `DESIGN.md:276`, `resumen.html:31-37`) | No existe: en todo `src/` no hay ningún `@keyframes` salvo el parpadeo del escaneo | **falta** | `StowBar.tsx` (`--i` por segmento, clase `enter` al pasar de escaneo a hecho) + `summary.css` (`@keyframes stow`, `ribs`, con `prefers-reduced-motion`) **Resuelto (2026-12-03): animación de estiba al terminar (`--i` por segmento, 420 ms, 30 ms de desfase, costillas al final, solo sin `prefers-reduced-motion`).** |
| S11 | Atenuar al señalar | Al señalar un segmento, una fila o una entrada de la leyenda, el resto baja al 35 % (`DESIGN.md:261`; `resumen.html:186-192`) | Solo funciona desde la leyenda. Ni el segmento ni las filas atenúan | simplificado | `StowBar.tsx:99-114` (hover y foco en los segmentos), `Recommendations.tsx` (las filas con categoría, que depende de S3) **Resuelto (2026-12-03): al señalar un segmento, una fila o la leyenda, el resto baja al 35 % (la tabla recibe `onRowActive` e `isDimmed`).** |
| S12 | Rótulo de la barra | h2 oculto y vista de tabla disponible | Rótulo visible «EN QUÉ SE USA EL DISCO» y «Ver como tabla» encima de la escala | menor (la vista de tabla la pide `DESIGN.md:261`) | `StowBar.tsx:84-96` **Resuelto (2026-12-03): el h2 de la barra es solo para lectores de pantalla; «Ver como tabla» pasa a la línea de «usados / libres».** |
| S13 | Título de la sección | «Qué puedes recuperar» | «Qué se puede liberar» | menor | i18n `summary.recsTitle` **Resuelto (2026-12-03): «Qué puedes recuperar».** |
| S14 | Etiqueta dentro del segmento | Solo si el segmento mide ≥ 96 px (`DESIGN.md:261`) | Umbral del 7 % del ancho (~70 px a 1280), y aparecen rótulos cortados («Aplicacio…» en `cap:03`) | menor | `StowBar.tsx:21,108` **Resuelto (2026-12-03): la etiqueta sale solo si el segmento mide 96 px o más (medido con `ResizeObserver`).** |

## 3. Resumen sin escanear e inicio

App: `cap:01-inicio-sin-disco-*` y `cap:02-resumen-sin-escanear-*` (la app arranca con C: ya elegido, así que el
estado «sin disco» no se llega a ver). No hay maqueta de este estado.

| # | Elemento | Diseño | App | Gravedad | Dónde se arregla |
|---|---|---|---|---|---|
| U1 | Estado vacío del disco | El sistema pide una sola acción primaria por vista y estados vacíos que enseñan (barra vacía con escala, aviso de qué pasará) | Pantalla en blanco bajo la cabecera, con un único botón secundario arriba a la derecha | simplificado | `SummaryScreen.tsx` (estado `idle` sin `doneId`): barra vacía con escala + «Escanear» como botón primario **Resuelto (2026-12-03): sin analizar: barra vacía con escala, usado y libre, aviso de qué pasará y «Escanear este disco» como botón principal.** |

## 4. Escaneo en curso (lo rehace otro agente: solo se anota)

Referencia: `maq: resumen.html?estado=escaneo` (`:146-183`), `screens/resumen-escaneo-*.png`; app:
`cap:03-resumen-escaneando-*`. En la captura (árbol sucio, a medio hacer) ya están la barra en vivo con el tramo
pendiente, la línea de progreso y la tabla «Lo más grande hasta ahora». Todavía falta: la ruta que se está leyendo
(«Leyendo D:\Juegos\…»), el nombre y tipo de la unidad y la frase «Primer análisis de esta unidad» en la cabecera
(dependen de R2/S6), y el h1 genérico «Resumen» (R4). **Resuelto (2026-12-03, lote Resumen): la línea de estado muestra «Leyendo D:Juegos…» (`current_path`, cortada por el final), y la cabecera lleva el nombre y tipo de la unidad.** La frase «Primer análisis de esta unidad» no se hizo: el cliente no sabe si hubo análisis previo. El separador de miles sale como «612.755» y en la maqueta
como «612 905»: es la norma `es-ES` de `Intl`, menor.

## 5. Explorar

Referencia: `maq: explorar.html`, `screens/explorar-*.png`, `screens/explorar-raiz-{mosaico,anillos}-*.png`; app:
`cap:06-explorar-raiz-modo-inicial-*`, `cap:07-explorar-raiz-modo{0,1}-*`, `cap:08-explorar-nivel1-*`,
`cap:08b-…nivel2-*`, `cap:09-explorar-protegida-enfocada-*`.

| # | Elemento | Diseño | App | Gravedad | Dónde se arregla |
|---|---|---|---|---|---|
| X1 | Vista inicial y orden del control | **Mosaico** primero y por defecto; «Mosaico \| Anillos» (`explorar.html:80-82`) | Arranca en **Anillos**, con el orden «Anillos \| Mosaico» | difiere | `src/features/explorer/Explorer.tsx:483-489` (estado inicial de `mode`) |
| X2 | **Rótulo de los bloques de primer nivel** del mosaico | Cada bloque lleva arriba su nombre y tamaño («uv 31 GB», «Docker 14 GB») y dentro las subcarpetas con rótulo pequeño | Los bloques de primer nivel (ProgramData, Juegos, Program Files, Windows, Users) **no tienen rótulo**: solo se leen algunas hojas profundas («carpeta-00 10,7 GB», «archivo-00 2,5 GB») | **falta** | `Explorer.tsx:584-641` (cabecera de 26 px por bloque, como en `explorar.html:152-154`) y `layout.ts` (reservar esa franja) |
| X3 | Alto del mapa | El mapa llena el alto disponible, hasta 20 px del borde inferior | Mosaico y anillos son cuadrados y dejan ~200 px vacíos debajo (`cap:07-…modo1`) | difiere | `src/features/explorer/explorer.css`, `layout.ts` (usar el rectángulo real del escenario) |
| X4 | Botón «Subir un nivel» (↑) | Primero de las migas, desactivado en la raíz | No existe (solo migas y Retroceso) | **falta** | `Explorer.tsx:463-482` |
| X5 | Ruta completa en el panel | Bajo el nombre, en letra estrecha (`explorar.html:198`) | No aparece | **falta** | `Explorer.tsx:379-417` (`aside.explorer-detail`) |
| X6 | Regla en el panel | «Cachés y temporales · regla «Caché de uv»» | Solo la categoría | **falta** | `Explorer.tsx:385-389` (el nodo ya sabe si hay candidato: `explorer-detail-add`) |
| X7 | «Abrir en el Explorador» | Botón secundario o ghost con icono de carpeta | No existe | **falta** — **decisión de el dueño**: REQ-057 prohíbe el plugin `opener`, así que haría falta un comando de Rust propio (como `ShellExecuteW` en la portable) con la ruta validada | `src-tauri/src/ipc/*` (comando nuevo) + `Explorer.tsx` |
| X8 | Cabecera de la lista de hijos | «CONTENIDO DE LOCAL · 80,2 GB» | La lista va sin cabecera | **falta** | `Explorer.tsx:420-446` |
| X9 | Pista de teclado | Pie del panel: `Intro` entra · `Retroceso` sube · `←` `→` recorren, con `<kbd>` | No existe (el teclado sí funciona) | **falta** | `Explorer.tsx` (pie del `aside`), `explorer.css` (estilo `kbd`) |
| X10 | Forma del panel | Columna de 320 px a todo el alto, con filete a la izquierda y en superficie | Tarjeta flotante con borde, más corta que el mapa | difiere | `explorer.css` |
| X11 | Panel en la raíz | En la raíz, el panel muestra el primer hijo («uv») | Muestra el disco «C:\» con la categoría «Otros» (falso: el disco no es «Otros») | difiere | `Explorer.tsx:385-389` (sin categoría para la raíz, o primer hijo como en la maqueta) |
| X12 | Animación de cambio de nivel | 240 ms (`opacity` 0,4→1, `scale` 0,985→1; `DESIGN.md:276`, `explorar.html:40-41`) | Sin animación (solo se vuelve a montar) | **falta** | `explorer.css` + clase al cambiar de nivel en `Explorer.tsx` |
| X13 | Texto de la cifra relativa | «De Local 38,7 %» (nombre del padre) | «De la carpeta 25,2 %» | menor | `Explorer.tsx:398-403`, i18n `explorer.shareLabel` |
| X14 | Leyenda de categorías bajo el mapa | No está en la maqueta | Está | menor (extra útil; se puede quedar) | — |
| X15 | Zonas protegidas | Rayado a 135° y candado en el bloque; nota en el panel | Bien: rayado, candado y «Zona protegida: solo se mide, sin acciones.» (`cap:09`) | — (conforme) | — |

**Estado (2026-12-03, lote Explorar): resuelto en 444b35a** los puntos X1 a X13, incluido X7 (comando nativo `open_in_explorer` con `SHOpenFolderAndSelectItems`, que recibe el id del escaneo y del nodo y valida la ruta en el backend; fila F1-17 del modelo de amenazas). X14 y X15 se quedan como estaban. Capturas de comprobación a 1280x800 en claro y oscuro con el cliente simulado.

## 6. Limpieza: lista, revisión, confirmación y resultado

Referencia: `maq: limpieza.html`, `limpieza.html?estado=confirmar`, `screens/limpieza-*.png`,
`screens/limpieza-confirmar-*.png`; app: `cap:10-limpieza-lista-*`, `cap:11-revisar-limpieza-*`,
`cap:22-revisar-para-siempre-*`, `cap:13-confirmar-*` (en realidad es el **resultado** de «Limpiar», porque el
simulador no ofrece borrado definitivo), `cap:14-resultado-simulacion-*`, `cap:21-registro-*`.

| # | Elemento | Diseño | App | Gravedad | Dónde se arregla |
|---|---|---|---|---|---|
| L1 | Pantalla «Limpieza» con lista | En el diseño, «Limpieza» abre directamente «Revisar limpieza». Se elige en el Resumen (S1/S2) | Pantalla intermedia con el manifiesto, casillas y una barra inferior «2 elegidos, 5 GB · Ver registro · Revisar limpieza» | difiere / extra | Decidir con S1/S2: si el Resumen recupera casillas y barra, esta lista puede quedarse como vista completa (con todos los candidatos y los informativos), pero sin duplicar la elección |
| L2 | **Registro / Historial** | «Historial» en el riel (R1); el texto promete que «cada limpieza queda en el Historial» | «Ver registro» enseña líneas crudas: hora ISO **en UTC** («2026-11-28T10:00:00Z»), id interno de la regla («temp-usuario») y códigos sin traducir («recycle recycled», «skipped:in_use») | simplificado (grave) | `src/features/cleanup/OplogPanel.tsx`: tabla manifiesto con fecha local, nombre de la regla traducido, destino, tamaño y estado legible. Pasa a la vista Historial de R1 |
| V1 | Casilla por grupo en Revisar | Cada grupo se puede excluir en la propia revisión | Sin casilla (se vuelve a la lista) | **falta** | `src/features/cleanup/ReviewScreen.tsx`  **Resuelto (2026-12-03, revisión de Limpieza): casilla por limpieza en la tarjeta; desmarcar rehace el plan con las que quedan (hace falta pasar `scanId` desde `CleanupView`).** |
| V2 | Selector «Papelera \| Para siempre» por grupo | Control segmentado en el grupo; «Para siempre» en rojo | El código existe (`ReviewScreen.tsx:251-263`), pero el simulador no tiene ningún candidato elegible y **no se pudo ver** | sin verificar | Añadir al simulador un candidato `seguro` + se regenera + `recycle` + `permanent_delete_allowed` (`src/ipc/mock.ts:~207`) y volver a capturar **Resuelto (2026-12-03): el simulador trae `chrome-cache` con borrado definitivo y el selector «Papelera | Para siempre» se ve en la revisión (capturas limpieza-v2).** |
| V3 | Panel «Se liberarán» | Columna de 300 px a todo el alto, con filete a la izquierda | Tarjeta flotante con borde y esquinas | difiere | `src/features/cleanup/review.css`  **Resuelto (2026-12-03, revisión de Limpieza): panel a todo el alto con filete a la izquierda y contenido fijo.** |
| V4 | Guía «Esto lo hace Windows, no spacewise» | Sección al pie de la revisión, con el comando Dism y «Copiar» | Está en el detalle desplegable de la fila (lista), no en la revisión | difiere | `ReviewScreen.tsx` (si hay candidatos `guide` relacionados)  **Resuelto (2026-12-03, revisión de Limpieza): sección «Esto lo haces tú, no spacewise» al pie, con las guías y «Copiar».** |
| V5 | Más archivos | «y 4809 archivos más · Ver la lista completa» | «100 archivos» y un «Ver todo» que pliega y despliega | menor | `ReviewScreen.tsx:~367`  **Resuelto (2026-12-03, revisión de Limpieza): «y N archivos más · Ver la lista completa» abre un diálogo con la lista.** |
| V6 | Volver | «Volver al resumen» | «Volver a la lista» | menor (sigue el flujo de L1) | —  **Resuelto (2026-12-03, revisión de Limpieza): el botón dice «Volver al resumen» cuando se le pasa `backTo="summary"`; falta que `CleanupView` lo pase.** |
| C1 | **Diálogo de borrado definitivo**: estructura | 460 px con cabecera, cuerpo y pie en `surface-2`; en el pie «Paso 1 de 2» y los botones; filete fuerte, la única sombra de la app y entrada 0,97→1 en 160 ms (`DESIGN.md:243,270`) | `Modal` genérico: un `h2` y párrafos sueltos, sin pie, sin paso, sin sombra ni filete y sin animación (`src/features/cleanup/Modal.tsx`, `cleanup.css:31-75`). Revisado en el código; no se pudo ver | simplificado | `Modal.tsx` + `cleanup.css` (y que `src/features/settings/ModalDialog.tsx` y `UpdateDialog.tsx` usen el mismo componente) **Resuelto (2026-12-03): un solo diálogo común, `src/components/ModalDialog.tsx` (cabecera, cuerpo y pie en surface-2, filete fuerte, sombra, entrada 0,97→1 con `prefers-reduced-motion`); lo usan Limpieza, Ajustes y Actualización. `Modal.tsx` se eliminó.** |
| C2 | Diálogo: contenido | Título con la cifra («Borrar 13 GB para siempre»), «no se puede deshacer», tarjeta del objetivo (nombre, tamaño, n.º de archivos y carpeta) y qué pasa después | Título genérico «Borrado definitivo» y una lista `ruta tamaño` en texto corrido | simplificado | `ReviewScreen.tsx:502-534` **Resuelto (2026-12-03): título «Borrar 2,5 GB para siempre», «no se puede deshacer», tarjeta por objetivo (nombre, tamaño, n.º de archivos y ruta) y qué pasa después.** |
| C3 | Casilla «Entiendo que no se puede deshacer» | Dentro del diálogo de la app | No está en la app: la pide el diálogo **nativo** de Windows (REQ-050) | difiere (justificado por la spec) | — (que el pie diga «Paso 1 de 2: después Windows pedirá la confirmación final») **Resuelto (2026-12-03): el pie dice «Paso 1 de 2» y, mientras Windows pide la confirmación, «Paso 2 de 2».** |
| C4 | Telón | Empieza bajo la barra de título (`inset: 32px 0 0 0`) | `inset: 0`: tapa también la barra de título | menor | `cleanup.css:31-37` **Resuelto (2026-12-03): el telón empieza bajo la barra de título (`inset: var(--size-titlebar) 0 0 0`).** |
| Res1 | Pantalla de resultado | Sin maqueta; el sistema pide manifiesto con filetes, cifras a la derecha y estado con marca y texto | Texto corrido («C:\…\Temp 3 GB Movido a la Papelera») en cajas con borde, y botones pegados al último bloque sin separación (`cap:13`, `cap:14`) | simplificado | `src/features/cleanup/ResultsPanel.tsx`, `cleanup.css` **Resuelto (2026-12-03): resultado como manifiesto: liberado total, reparto por destino (Papelera / herramienta / para siempre), filas con filetes y estado con marca, omitidos aparte con motivo traducido y nota de restaurar desde la Papelera.** |

## 7. Ajustes y actualización

App: `cap:16-ajustes-*`, `cap:16b-…-completo-*`, `cap:18-ajustes-portable-*`, `cap:17-aviso-actualizacion-*`.
No hay maqueta: se compara con `DESIGN.md`.

| # | Elemento | Diseño | App | Gravedad | Dónde se arregla |
|---|---|---|---|---|---|
| A1 | Opciones de una sola elección (idioma, tamaño en disco o lógico) | **Control segmentado**: pista `track` y la pieza activa en superficie (`DESIGN.md:273`). El amarillo solo para acción (`DESIGN.md:208,281`) | Botones rellenos de **amarillo grúa** para la opción elegida: hay dos o tres amarillos en la misma vista | difiere | **Resuelto 2026-12-03**: `src/components/Segmented.tsx` (común con Explorar) en `SettingsScreen.tsx`, también para el tema |
| UD1 | Diálogo de actualización | Estructura de diálogo con pie en `surface-2` | Tiene sombra y radio, pero no pie diferenciado | menor | **Resuelto 2026-12-03**: `ModalDialog` con cabecera, cuerpo y pie en `surface-2`, sombra y animación (`UpdateDialog.tsx`) |

---

## Arreglos propuestos, en orden y por lotes

Cada lote toca ficheros distintos, para poder repartirlos en paralelo. Dos excepciones a tener en cuenta:
1. **i18n** (`src/i18n/es.json`, `en.json`) lo tocan casi todos los lotes: que cada lote añada sus claves en un
   bloque propio y se fusionen en serie (o que un solo agente las aplique al final).
2. **Contrato IPC** (`src/ipc/types.ts`, `src-tauri/src/ipc/*`, `src/ipc/__contract__/`): ahora mismo lo está
   editando otro agente (el de la pantalla de escaneo). El lote D espera a que termine.

| Orden | Lote | Contenido | Ficheros (solo de este lote) | Depende de |
|---|---|---|---|---|
| 1 | **A — Marco y Historial** | R1 (vista Historial con el registro legible, L2), R4 (quitar el h1 genérico: el disco o la tarea es el título; en Explorar las migas arriba), R3 (minibarra por categorías), R5 (casilla propia global), atajos Alt+1…5 | `src/app/Shell.tsx`, `src/app/state.tsx`, `src/styles/global.css`, nueva `src/features/history/**`, `src/features/cleanup/OplogPanel.tsx` (se mueve o se reutiliza) | — |
| 2 | **D — Datos que faltan del backend** | `DriveDto.label`, `filesystem` y tipo de medio (R2, S6); `CandidateDto.category` (S3) y descripción corta (S4); zonas protegidas medidas para el manifiesto (S5); candidato de borrado definitivo en el simulador (V2) | `src-tauri/src/ipc/*`, `crates/*` según haga falta, `src/ipc/types.ts`, `src/ipc/__contract__/*`, `src/ipc/mock.ts`, `src/ipc/contract.test.ts` | que termine el agente del escaneo (comparte el contrato) |
| 3 | **C — Resumen** | S1 (barra de acción anclada), S2 (casillas), S10 (animación de estiba), S8+S9 (leyenda de 10 entradas con %), S11 (atenuar desde el segmento y la fila), S7, S12–S14, U1 (estado vacío), y luego la cabecera con R2/S6 | `src/features/summary/SummaryScreen.tsx`, `StowBar.tsx`, `Recommendations.tsx`, `summary.css`, `model.ts` | que termine el agente del escaneo (mismos ficheros); D para S5, S6 y el nombre del disco |
| 3 | **E — Explorar** | X1, X2, X3, X4, X5, X6, X8, X9, X10, X11, X12, X13 (X7 espera la decisión de el dueño) | `src/features/explorer/Explorer.tsx`, `layout.ts`, `explorer.css` | — (en paralelo con C) |
| 3 | **F — Limpieza, diálogos y resultado** | C1+C2+C4 (diálogo común con cabecera, cuerpo, pie, paso, sombra y animación), Res1 (resultado como manifiesto), V1, V3, V4, V5; S3 en la tabla cuando D lo traiga | `src/features/cleanup/Modal.tsx`, `ReviewScreen.tsx`, `ResultsPanel.tsx`, `CandidateTable.tsx`, `CleanupView.tsx`, `cleanup.css`, `review.css`, `candidate-table.css` | D solo para S3 |
| 4 | **G — Ajustes y actualización** | A1 (control segmentado en vez de amarillos), UD1 (usar el diálogo común de F) | `src/features/settings/SettingsScreen.tsx`, `settings.css`, `ModalDialog.tsx`, `src/features/update/UpdateDialog.tsx` | F (diálogo común) |

Decisiones que quedan para el dueño:
- **«Abrir en el Explorador» (X7)**: hace falta un comando nativo nuevo, por la restricción de REQ-057.
- **Dónde se elige qué limpiar (L1)**: en el Resumen, como en la maqueta, o en la lista de Limpieza, como ahora.
  Recomendación: lo de la maqueta (casillas y barra en el Resumen), dejando Limpieza como lista completa.

Al terminar los lotes, conviene repetir esta comparación con capturas. El revisor de T37 dio por buena la
interfaz sin comparar estado por estado.

## Datos del backend ya disponibles (lote D, 2026-12-03)

Campos nuevos del contrato IPC para los lotes de UI. Todos salen en `src/ipc/types.ts` y en los fixtures de
`src/ipc/__contract__/`. Los marcados «opcional en el tipo» los manda siempre el backend; solo son opcionales
para que los fixtures hechos a mano sigan compilando (leerlos con `?? 'unknown'` / `?? 'other'`).

| Punto | Dónde | Campo | Tipo |
|---|---|---|---|
| R2, S6 | `DriveDto` | `label` (se omite si el volumen no tiene) | `string?` |
| S6 | `DriveDto` | `filesystem` (`NTFS`, `exFAT`...; se omite si no se lee) | `string?` |
| S6 | `DriveDto` | `media`: `nvme`, `ssd`, `hdd`, `removable`, `unknown` | `DriveMedia?` (opcional en el tipo) |
| S6 | `FinishedEvent` | `files`, `elapsed_ms` (todo el análisis, con reglas), `finished_at_ms` (epoch en ms; formatear en hora local) | `number` |
| S3 | `CandidateDto` | `category`: categoría del nodo en el árbol, la del color de la barra | `Category?` (opcional en el tipo) |
| S4 | `CandidateDto` | `desc_es`, `desc_en`: frase corta de la regla (47 reglas del seed, `pickLocalized`) | `string?` |
| S5 | `RecommendationsPage` | `protected_zones`: carpetas protegidas más externas (hasta 3 niveles, máx. 12, de mayor a menor) con `node_id`, `name`, `path`, `name_es?`, `name_en?`, `on_disk`, `logical`, `is_dir` | `ProtectedZoneDto[]?` (opcional en el tipo) |
| Escaneo | `ProgressEvent` | `current_path`: carpeta que se lee, muestreada cada ~500 ms; no viene en el primer ni el último evento | `string?` |
| V2 | simulador | `createMockIpc({ permanentDeleteCandidate: true })` añade la regla `chrome-cache` (seguro, se regenera, papelera, borrado definitivo); `src/main.tsx` lo activa en el modo simulado. Las categorías del simulador ya pesan distinto | — **Resuelto (2026-12-03): el simulador trae `chrome-cache` con borrado definitivo y el selector «Papelera | Para siempre» se ve en la revisión (capturas limpieza-v2).** |

Sigue pendiente de UI: usar todo esto (R2, S3, S4, S5, S6, ruta en lectura). El número de archivos de S6 es
`FinishedEvent.files`; la hora, `finished_at_ms`.

**Estado (2026-12-03, lote Limpieza): resuelto** el color de categoría y la descripción de la regla en cada fila (S3, S4 en Limpieza), las zonas protegidas con candado y rayado y sin acciones (S5 en Limpieza), V2, C1 a C4 y Res1. El texto «Omitido porque cambió o está en uso (otro programa lo estaba usando)» pasa a «Omitido (otro programa lo estaba usando)», también en Historial. V1, V3, V4, V5 y V6 resueltos en la revisión (V1 y V6 esperan un cambio de una línea en `CleanupView`).

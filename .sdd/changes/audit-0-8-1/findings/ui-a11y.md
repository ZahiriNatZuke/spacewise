# Hallazgos: accesibilidad y calidad de la interfaz

Revisado: `src/components`, `src/app` (Shell, TitleBar, App), `src/styles` (tokens y global; panels en parte), pantallas de `src/features` (mapa, limpieza, duplicados, resumen, historial, programación, ajustes, experto, ayuda, recorrido, nube, actualización, fallo, acerca de), pruebas e2e de accesibilidad, teclado y ventana pequeña. No revisado: la mayoría de los CSS de pantalla (solo búsquedas dirigidas); capturas, solo Ajustes en claro (el resto no aportaba a foco ni teclado); nada ejecutado. Las tools `local_*` no estaban disponibles.

## Contrastes calculados (WCAG 2.2; tokens de `src/styles/tokens.css`)

Umbral: 4,5:1 texto; 3:1 texto grande, bordes de controles y foco. El teñido con el acento de Windows guarda la luminosidad, así que las razones se mantienen.

| Pareja | Claro | Oscuro | Veredicto |
|---|---|---|---|
| ink sobre bg / surface / track | 15,25 / 16,89 / 13,71 | 15,07 / 13,53 / 10,76 | bien |
| ink-2 sobre bg / surface / track | 6,62 / 7,34 / 5,95 | 7,98 / 7,16 / 5,69 | bien |
| ink-3 sobre bg / surface / surface-2 / track | 4,95 / 5,48 / 5,13 / 4,45 | 5,64 / 5,07 / 4,49 / 4,03 | justo por debajo en track (y surface-2 oscuro) |
| accent sobre bg / track | 5,81 / 5,23 | 10,18 / 7,26 | bien |
| danger sobre bg / track | 5,77 / 5,19 | 7,19 / 5,13 | bien |
| ok sobre bg / track | 4,74 / 4,26 | 8,11 / 5,79 | justo en track claro |
| warn sobre bg / track | 5,20 / 4,68 | 8,52 / 6,08 | bien |
| rail-ink sobre rail / hover / active | 10,55 / 8,75 / 6,65 | 12,80 / 10,62 / 8,39 | bien |
| rail-ink-2 sobre rail / hover / active | 6,63 / 5,50 / 4,18 | 6,69 / 5,55 / 4,39 | en active se usa rail-ink (bien) |
| **focus sobre rail / hover / active** | **2,36 / 1,95 / 1,48** | 7,21 / 5,98 / 4,73 | **falla en claro** |
| focus sobre bg / surface / track | 4,63 / 5,13 / 4,16 | 8,37 / 7,52 / 5,98 | bien |
| rule-strong (borde de botones y campos) sobre bg / surface | 1,61 / 1,78 | 2,09 / 1,88 | por debajo de 3:1 |
| action-ink/action, danger-ink/danger, accent-ink/accent | 9,22 / 6,57 / 6,62 | 10,64 / 7,49 / 10,18 | bien |
| tinta de categoría sobre su color (la peor) | 4,52 (personal) | 4,92 (cache) | bien |
| color de categoría sobre surface (dev, cache, system) | 2,46 / 2,47 / 2,80 | 4,43 o más | el gráfico lleva nombre y cifra en leyenda |

## Hallazgos

### A11Y-1 · media · accesibilidad
**El anillo de foco casi no se ve en el lateral y la barra de título con tema claro**
- Dónde: `src/styles/global.css:90-93` (`:focus-visible` con `--color-focus`), `src/styles/tokens.css:167` (`#0b6bcb`) sobre `--color-rail` `#173a33`; `.titlebar-button:focus-visible` en `global.css` solo cambia el `outline-offset`.
- Qué pasa: el azul de foco sobre el verde del marco da 2,36:1 (1,95 en hover, 1,48 en el elemento elegido). No hay regla que lo cambie dentro de `.rail` ni `.titlebar`.
- Escenario: en tema claro, recorrer con Tab los discos, las secciones o los botones de ventana: no se sabe dónde está el foco (WCAG 1.4.11 y 2.4.7). axe no mide el contraste del foco.
- Arreglo propuesto: en `.rail, .titlebar { --color-focus: var(--color-rail-ink); }` (o un token `--color-rail-focus`); prueba en `tokens` que calcule foco contra rail, hover y active en los dos temas.
- Confianza: alta

### A11Y-2 · media · accesibilidad
**El diálogo modal pierde el teclado: Escape deja de funcionar y Tab se escapa a la pantalla de atrás**
- Dónde: `src/components/ModalDialog.tsx:30-59` (el `keydown` cuelga de la caja; la caja no tiene `tabIndex` y el fondo no es `inert`); `src/app/Shell.tsx:309-320` (Alt+1…7 no mira si hay un diálogo, F1 sí en la 293); `src/features/cloud/FreeUpDialog.tsx:75-103`.
- Qué pasa: si el foco cae en `body`, la caja ya no recibe las teclas: ni Escape ni el círculo de Tab.
- Escenario: (a) clic en el texto del diálogo (la lista de rutas de «Borrar para siempre», las notas de versión) y luego Escape: no cierra; Tab desde el final sale a la app. (b) «Liberar espacio»: el botón se desactiva mientras trabaja y el informe reutiliza el mismo diálogo, así que el foco queda en `body` y Escape no cierra el informe. (c) con un diálogo abierto, Alt+2 cambia de sección por detrás.
- Arreglo propuesto: `tabIndex={-1}` en `.dialog`, escuchar en `window` (o `<dialog showModal>`), recuperar el foco cuando cambian las acciones, y en el atajo de secciones salir si existe `[aria-modal="true"]`. Prueba e2e: clic en el cuerpo, Escape, Tab y Alt+2.
- Confianza: alta por lectura (comportamiento de foco de Chromium); falta ejecutarlo.

### A11Y-3 · media · accesibilidad
**El foco se pierde al analizar, al editar tareas, al quitar elementos y al enviar desde el mapa**
- Dónde: `src/features/summary/ScanMenu.tsx:397-412 (choose)` y `SummaryScreen.tsx` (cabecera y sección «sin analizar» desaparecen); `src/features/schedule/SchedulePanel.tsx` (botón «Nueva»/«Editar» → formulario, «Guardar»/«Cancelar», borrar tarea); `src/features/settings/ExclusionsSection.tsx` (campo `disabled` mientras guarda, botón «Quitar»); `src/features/explorer/SmallItems.tsx` + `Explorer.tsx` (`onBack={() => setListed(null)}`); `src/features/explorer/DetailPanel.tsx` («Añadir a limpieza», «Enviar a la Papelera»); `src/features/cleanup/ReviewScreen.tsx` («Quitar» de una fila).
- Qué pasa: el elemento enfocado se desmonta o se desactiva y nadie mueve el foco; queda en `body`. La app ya lo resuelve en `ApprovedToolsSection` y en «Analizar» de Limpieza, pero no en estos sitios.
- Escenario: con teclado o Narrador, pulsar «Analizar ahora» en Resumen, o «Nueva tarea»: hay que recorrer otra vez toda la ventana desde el principio y no se anuncia qué se abrió. En exclusiones, tras Intro en el campo, para añadir la segunda hay que volver a llegar con Tab.
- Arreglo propuesto: en cada caso enfocar el destino (título del escaneo o «Cancelar», título del formulario, el campo, el título del panel, la fila siguiente); usar `aria-disabled` en vez de `disabled` mientras se trabaja. Pruebas en `e2e/keyboard.spec.ts` con `toBeFocused`.
- Confianza: alta (las pruebas actuales de foco no cubren estos casos)

### A11Y-4 · media · accesibilidad
**El progreso de duplicados (y el del mapa de la nube) se lee sin parar con lector de pantalla**
- Dónde: `src/features/duplicates/DuplicatesScreen.tsx:86-111` (`role="status"` envuelve fase, barra y cuenta de archivos); `src-tauri/src/ipc/manual.rs:36` (`PROGRESS_EVERY` 150 ms); `src/features/cloud/CloudScreen.tsx:180-185`.
- Qué pasa: `role="status"` es atómico y vivo: cada evento vuelve a anunciar el bloque entero, hasta unas 6 veces por segundo.
- Escenario: buscar duplicados en un disco grande con Narrador: cola de anuncios que tapa todo lo demás durante la búsqueda. `ScanProgress` ya lo evita (anuncia de 10 en 10 %).
- Arreglo propuesto: quitar `role="status"` del contenedor y poner una línea oculta que solo cambie por fase (y cada 10 %), como en `ScanProgress`. Prueba: el texto de la región viva no cambia entre dos eventos de la misma fase.
- Confianza: alta en el código; el efecto con Narrador lo confirma el dueño.

### A11Y-5 · media · interfaz
**Un error al guardar en Ajustes aparece arriba del todo, fuera de la vista**
- Dónde: `src/features/settings/SettingsScreen.tsx` (`saveError` se pinta antes de `.settings-groups`); `ExclusionsSection.tsx` (solo hace `if (await store(...)) setDraft('')`).
- Qué pasa: todos los ajustes son una sola pantalla que se desplaza; el motivo del rechazo sale encima del primer grupo y el campo no queda marcado (`aria-invalid`, `aria-describedby`).
- Escenario: en «Qué se limpia», escribir un patrón que el backend rechaza y pulsar «Añadir»: a la vista no pasa nada (ver `design/screens/current/ajustes-claro.png`: el campo está al final de la primera pantalla y, desplazado, el aviso queda fuera).
- Arreglo propuesto: mostrar el error junto al control que falló, asociado al campo. Prueba: el aviso es descendiente de la fila de exclusiones y está en el viewport.
- Confianza: alta

### A11Y-6 · baja · accesibilidad
**Los bordes de los campos de texto y listas desplegables no llegan a 3:1**
- Dónde: `src/styles/global.css:210-217` (`border: ... var(--color-rule-strong)`), tokens `#b7c2be` / `#3f4e4a`.
- Qué pasa: borde sobre fondo 1,61–1,78 en claro y 1,66–2,09 en oscuro; el relleno del campo tampoco se distingue del fondo. WCAG 1.4.11.
- Escenario: con baja visión, el campo de exclusiones o el buscador de «Archivos» casi no se distingue como campo.
- Arreglo propuesto: usar `--color-ink-3` (el de las casillas) o un token de borde de campo ≥ 3:1; prueba de contraste en tokens.
- Confianza: alta

### A11Y-7 · baja · accesibilidad
**El gráfico de uso del Historial crea un «botón» tabulable por día que no hace nada**
- Dónde: `src/features/history/UsageHistory.tsx` (`circle.usage-hit`, `tabIndex={0}`, `role="button"`, sin `onClick` ni teclado).
- Qué pasa: el lector anuncia «botón» y pulsar no tiene efecto; con meses de historial son decenas de paradas de Tab, sin tope (`dailyPoints` no recorta).
- Escenario: 90 días de análisis: 90 Tab para pasar del gráfico. La vista de tabla ya existe.
- Arreglo propuesto: una sola parada de Tab con flechas (como el mapa) y `role="img"` por punto. Prueba: un solo elemento con `tabindex=0` en el gráfico.
- Confianza: alta

### A11Y-8 · baja · accesibilidad
**El panel de Ayuda puede tapar por completo el elemento que tiene el foco**
- Dónde: `src/features/help/help.css:1-15` (fijo, 420 px, sobre el contenido); `HelpPanel.tsx` (no modal, el foco puede salir).
- Qué pasa: con el panel abierto, Tab lleva a controles que quedan debajo (WCAG 2.4.11).
- Escenario: ventana de 1100 px, Ayuda abierta, Tab hasta «Analizar ahora» de la cabecera del disco: el foco está detrás del panel.
- Arreglo propuesto: reservar el ancho del panel en `.content-area` mientras esté abierto, o cerrarlo cuando el foco salga. Prueba e2e con `elementFromPoint` sobre el elemento enfocado.
- Confianza: media (por geometría; falta verlo en ejecución)

### A11Y-9 · baja · interfaz
**Historial no ofrece reintentar cuando falla la lectura**
- Dónde: `src/features/history/HistoryScreen.tsx` (`StateMessage kind="error"` sin `action`), `UsageHistory.tsx` (igual).
- Qué pasa: Limpieza, Ajustes, Explorar y Programación tienen «Reintentar»; aquí el error no dice qué hacer.
- Escenario: falla `getOplog` (registro ocupado): solo queda cambiar de pantalla y volver, sin que se diga.
- Arreglo propuesto: añadir la acción «Reintentar»; prueba con el mock que falla una vez.
- Confianza: alta

### A11Y-10 · baja · interfaz
**Dos estilos distintos para el botón destructivo de confirmación**
- Dónde: `.danger` en `ReviewScreen.tsx` y `RecycleBin.tsx` (`src/components/dialog.css:83-86`) frente a `.btn-danger` en Ajustes y Programación (`global.css:177-189`).
- Qué pasa: `.danger` queda más bajo (32 px frente a 36), sin negrita, con borde gris y sin reacción al pasar el ratón.
- Escenario: justo las dos acciones que borran archivos son las que menos se distinguen.
- Arreglo propuesto: usar `btn-danger` en los dos y borrar `.danger`. `e2e/buttons.spec.ts` puede comprobarlo.
- Confianza: alta

## Dudas (sin confirmar)
- Muchos `role="status"` se montan ya con su texto (`CopyLine`, mensaje de exportar en Historial, resultado de `RecycleMessage`): Narrador puede no anunciarlos. Lo confirma la prueba manual del dueño.
- Pie de los diálogos con tres botones largos en francés o italiano (`.dialog-actions` sin `flex-wrap`, caja de 460 px con `overflow: hidden`): `small-window.spec.ts` no abre diálogos, Ayuda, Nube ni bienvenida.
- El gráfico de limpiezas distingue liberado y Papelera por color (verde y azul) sin patrón; hay texto al enfocar y en la lista, así que no lo doy como fallo.
- `ink-3` sobre `track` (4,45 claro, 4,03 oscuro) y `ok` sobre `track` claro (4,26): no vi un texto concreto con esa combinación; axe pasa en las pantallas que recorre (solo es y en).

## Lo que está bien (máximo 5 líneas)
- axe (WCAG 2.2 AA) en ambos temas, contraste forzado, «reducir animaciones», enlace de salto y `lang` según idioma.
- El mapa se maneja con flechas, Intro y Espacio, y el panel lateral es su alternativa en lista; barras con vista de tabla.
- `ScanProgress` dosifica los anuncios; cambiar de paso en Limpieza lleva el foco al título; el recorrido atrapa el foco bien.

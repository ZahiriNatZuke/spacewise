# Specification: Spacewise 0.4: revisión de UX de toda la app

## Summary

Limpiar pasa a ser elegir y confirmar, con cifras que se cumplen y sin bloqueos sin explicar. El mapa se puede tocar, leer y
recorrer sin saltos. El resto de las pantallas contesta primero a la pregunta que trae a la persona. Las protecciones del
motor no se relajan.

Referencia visual: `design/mockups/v04/`. Los textos de `ux-critica.md`, apartado 5, son los de partida.

## Requirements

### Limpieza

- **REQ-001** — Hay una sola lista de limpieza, en Limpieza, y una sola selección: lo marcado sigue marcado al cambiar de
  pantalla y volver, y se vacía con un análisis nuevo o al cambiar de disco. De entrada solo viene marcado lo seguro, como
  hasta ahora. Cambiar las exclusiones anula el plan preparado. Una limpieza en marcha, su progreso y su resultado siguen a
  la vista aunque se cambie de disco. Resumen no tiene lista.
  - Request: "el paso a paso para limpiar el espacio es un poco burocratico"
  - Verify: test `src/features/cleanup`, `src/app`
- **REQ-002** — La lista se divide en «Se vuelve a crear solo», «Míralo antes», «Papelera», «Necesita administrador» (solo si
  hay algo) y «Protegido» (una línea plegada con el número de carpetas). Dentro de cada grupo, de mayor a menor. Solo el primer
  grupo tiene casilla de grupo. Lo que solo se puede limpiar a mano va plegado aparte, «Para hacer a mano», con su guía y sin
  casilla. Lo que solo se informa (discos de red, extraíbles sin Papelera, riesgo alto) va con «Protegido», con su motivo. No se listan filas que liberan 0 B.
  - Request: "es muy complejo, habria que darle una revisada importante"
  - Verify: test `src/features/cleanup`
- **REQ-003** — Las rutas de una misma regla y del mismo modo de limpiar (normal o con administrador) forman una sola fila con su número de carpetas, que se ven al desplegarla y se
  pueden marcar por separado ahí. Todas las pantallas cuentan filas, no rutas. Enmienda del 2026-12-14, aprobada por el
  usuario ese día: lo de administrador va entero, sin casillas por carpeta, porque el ayudante limpia la regla completa.
  - Request: derived: hallazgo 6, «9 limpiezas» pasan a ser «4 limpiezas»
  - Verify: test `src/features/cleanup`
- **REQ-004** — Ningún botón del flujo se queda apagado sin decir qué falta: sin nada elegido, «Elige qué limpiar» recibe el
  foco y lleva a la primera casilla; con algo elegido, «Continuar».
  - Request: "el boton de continuar se pone deshabilitado, pero casi no lo parece y no da indicios de que es lo que falta"
  - Verify: test `src/features/cleanup`; manual con teclado y Narrador
- **REQ-005** — La confirmación es una pantalla con la lista exacta, las dos cifras separadas («Va a la Papelera» y «Libre al
  terminar», esta con «hasta» si interviene una herramienta) y un único botón que borra, con el texto que corresponda a lo que
  va a pasar. Volver a elegir conserva la selección.
  - Request: "parece que estas haciendo la declaracion de la renta"
  - Verify: test `src/features/cleanup/ReviewScreen.test.tsx`
- **REQ-006** — Una herramienta sin permiso queda fuera en un bloque propio, no suma en las cifras y no impide limpiar el
  resto. Al darle permiso se incorpora; si se cancela, sigue fuera. Una herramienta no fiable o bloqueada dice por qué y qué hacer,
  sin botón de permiso.
  - Request: derived: hallazgo 2
  - Verify: test `src/features/cleanup`, `src-tauri/src/ipc/tests/clean.rs`
- **REQ-007** — En la confirmación, comandos, rutas de ejecutables, SHA-256, guías manuales de una herramienta que no puede correr, «Simular sin borrar» y «Borrar para siempre» están tras
  «Detalles» en cada fila. Un aviso que cambie la decisión nunca queda dentro.
  - Request: "parece que estas … llenando un formulario de visa"
  - Verify: test `src/features/cleanup`
- **REQ-008** — Desde cada fila que va a la Papelera o se borra para siempre se abre la lista de sus archivos, por carpetas,
  por tramos y con buscador, con la frase «Según el análisis de las HH:MM». La suma coincide con la cifra de la fila: cada archivo
  muestra lo que aporta y, si es 0, por qué (protegido, en la nube, compartido con otra carpeta). Se dice cuántos no se pudieron
  leer. En lo que limpia una herramienta no hay lista, y una frase lo explica: «pnpm decide qué paquetes sobran».
  - Request: derived: hallazgo 4
  - Verify: test `src-tauri/src/ipc/tests`, `src/features/cleanup`
- **REQ-009** — Durante la limpieza se ve qué se está limpiando y cuántas van («2 de 4»), y «Detener» termina lo que está a
  medias sin empezar lo demás. El resultado dice lo hecho y lo que no empezó.
  - Request: derived: crítica, apartado 5, estado «Trabajando»
  - Verify: test `crates/cleaner/tests`, `src-tauri/src/ipc/tests/clean.rs`, `src/features/cleanup`
- **REQ-010** — El resultado muestra el espacio ganado medido en el disco antes y después, separado de lo que sigue en la
  Papelera. Si todo fue a la Papelera, no se anuncia ninguna ganancia. Si la medida falla o sale negativa, se da la estimación
  solo de lo borrado para siempre, dicho como estimación; para lo que hizo una herramienta, «no se pudo medir». Vaciar la Papelera
  también se mide antes y después.
  - Request: derived: hallazgo 3
  - Verify: test `src-tauri/src/ipc/tests/clean.rs`, `src/features/cleanup/ResultsPanel`
- **REQ-011** — Si algo falla, el resultado lo pone primero, con el motivo y qué hacer, y ofrece «Reintentar lo que falló», que
  crea un plan nuevo con esos candidatos y vuelve a pasar todas las comprobaciones y, si tocan, las confirmaciones.
  - Request: derived: crítica, apartado 5, «Parcial»
  - Verify: test `src/features/cleanup`
- **REQ-012** — La Papelera del disco elegido se ve con su tamaño en Limpieza y en Resumen, y se vacía desde ahí en cualquier
  momento, también con un análisis guardado. Solo se vacía la de ese disco: si entre la pregunta y el borrado la letra pasa a ser
  otro disco, no se borra nada. Solo se ofrece en discos locales con Papelera y queda en el historial con su disco. Se mantienen las dos confirmaciones, la de la app y la
  de Windows, y las dos nombran el disco. Desaparece el comando para copiar.
  - Request: derived: hallazgo 8
  - Verify: test `crates/cleaner`, `src-tauri/src/ipc/tests/clean.rs`; manual en un disco de prueba
- **REQ-013** — Ajustes lista las herramientas permitidas, con su ruta conocida y la fecha del permiso, y permite retirar cada
  una. Los permisos anteriores a la 0.4 siguen valiendo y salen como «sin datos»; los dados en la 0.4 valen también en la 0.3.2.
  Retirado el permiso, la herramienta vuelve a pedirlo. Un fallo al leer los permisos nunca los borra.
  - Request: derived: crítica, apartado 5, aprobar sin frenar
  - Verify: test `crates/cleaner`, `src/features/settings`

### Explorar

- **REQ-014** — En anillos y mosaico, un clic selecciona y fija el panel; doble clic, Intro o «Entrar» bajan de nivel. Los
  botones del panel actúan siempre sobre lo seleccionado, nunca sobre lo que señala el ratón.
  - Request: "en el mapa un clic selecciona y el doble clic entra" (decisión del 2026-12-14)
  - Verify: test `src/features/explorer`
- **REQ-015** — Al señalar una pieza cambia su relleno, el resto se atenúa, sale una etiqueta junto al puntero y, en los
  anillos, el centro muestra su nombre, tamaño y porcentaje. Señalar una fila del panel resalta su pieza.
  - Request: "los efectos de hover son meramente basicos"
  - Verify: test `src/features/explorer`; manual en la app real
- **REQ-016** — Al cambiar de nivel, las piezas pasan de su sitio al nuevo sin que el gráfico se vacíe ni salte, aunque los
  datos tarden. Un clic durante el cambio lo termina y empieza el siguiente. Con «reducir animaciones», fundido de 80 ms. Por
  encima del tope de piezas medido, fundido de 120 ms.
  - Request: "hay elementos rotos en los graficos una vez nevagas, las transiciones entre uno y otro son terribles"
  - Verify: test `src/features/explorer`; manual en la app real con una carpeta de más de 400 piezas, sin fotogramas de más de 50 ms
- **REQ-017** — El foco de teclado es una forma propia, por encima de todas las piezas, que sigue su contorno y solo sale con el
  teclado.
  - Request: "el efecto de focus u outline es terrible en todos los casos"
  - Verify: test `src/features/explorer`; captura de la app real
- **REQ-018** — Nombre en todo arco de 56 px o más y también tamaño desde 110 px; en el mosaico, en toda pieza de 72×28 px o
  más. Letra de 11 px en los arcos y separación de 1 px entre piezas. Enmienda del 2026-12-14, aprobada por el usuario ese
  día: las piezas que agrupan «N más» no llevan nombre; su trama sale en la leyenda y su detalle en el panel.
  - Request: "los textos muy grandes, los bordes muy gruesas"
  - Verify: test `src/features/explorer`; captura
- **REQ-019** — El nivel y los hermanos de una misma categoría se distinguen por claridad sin cambiar el color de la categoría;
  «elementos pequeños» y «protegido» tienen su trama y salen en la leyenda. Todo rótulo tiene contraste de 4,5:1 o más en los dos
  temas y la paleta vuelve a pasar el validador.
  - Request: "el diseño de colores chirria mucho en el modo anillos"
  - Verify: test de contraste en `src/features/explorer`; cmd `validate_palette.js` de la skill dataviz
- **REQ-020** — Dentro de una carpeta, el centro de los anillos es un botón que sube un nivel.
  - Request: "se debe tomar ejemplo de librerias e implementaciones similares"
  - Verify: test `src/features/explorer`
- **REQ-021** — Explorar dice, en una línea, la diferencia entre lo que suma el mapa y lo que usa el disco, y una carpeta con
  varias categorías lo dice en el panel.
  - Request: derived: hallazgo 14
  - Verify: test `src/features/explorer`

### Volver otro día y Resumen

- **REQ-022** — Bajo la barra, Resumen dice cuánto se puede recuperar («hasta X que se vuelven a crear · Y más si los
  revisas»), con un botón que lleva a Limpieza, y la línea de la Papelera si tiene algo.
  - Request: derived: hallazgo 15
  - Verify: test `src/features/summary`
- **REQ-023** — Con un análisis guardado, la acción principal de Resumen y de Limpieza es «Analizar ahora». Explorar abre el
  mapa guardado directamente, con una franja con su fecha y «Analizar ahora». Toda cifra guardada lleva su fecha al lado.
  - Request: derived: hallazgos 9 y 14
  - Verify: test `src/features/summary`, `src/app`
- **REQ-024** — El análisis con permisos de administrador sale en un menú junto a «Analizar» y en «Sistema y no contabilizado»,
  no como enlace suelto.
  - Request: derived: hallazgo 16
  - Verify: test `src/features/summary`

### Historial, Ajustes y textos

- **REQ-025** — Historial abre con el disco elegido y pone primero las limpiezas, una fila por limpieza (las anteriores a la 0.4, una por día), con «Abrir la
  Papelera» cuando aún puede haber algo que restaurar. Después, la evolución, con un punto por día, y los cambios de carpeta, que
  llevan a esa carpeta en el mapa si existe en el análisis cargado.
  - Request: derived: hallazgo 17
  - Verify: test `src/features/history`, `src-tauri/src/ipc/tests`
- **REQ-026** — Programar limpiezas se abre desde Limpieza. Ajustes tiene tres grupos, General, Qué se limpia y Avanzado. El
  rojo lleno solo aparece dentro del diálogo que confirma un borrado.
  - Request: derived: hallazgo 18
  - Verify: test `src/features/settings`, `src/features/schedule`
- **REQ-027** — Un solo vocabulario en español («analizar», «disco», «limpieza» solo para la acción, «Spacewise») y su
  equivalente en inglés, con una comprobación automática que falla si vuelve una palabra retirada.
  - Request: derived: hallazgo 19
  - Verify: cmd `node scripts/check-i18n-keys.mjs`

### Nube

- **REQ-028** — La unidad virtual de la nube sale aparte como «Nube», no como un disco más. Al elegirla se ve cuánto ocupa en
  este equipo, que sus archivos están en la nube, «Liberar espacio» si se puede, y un enlace al almacenamiento del proveedor, tomado
  de una lista cerrada del programa.
  - Request: "como carajo se hace para poder analizar la unidad de google drive?"
  - Verify: test `src/features/cloud`, `src-tauri/src/ipc/tests`
- **REQ-029** — Se mide si recorrer solo nombres y tamaños de esa unidad provoca descargas o crecimiento de su caché. Si no las
  provoca, se ofrece un mapa de solo lectura: el motor rechaza cualquier limpieza sobre él, no entra en el historial ni en los
  análisis guardados, y el análisis del disco que había se conserva; si las provoca, no se ofrece y la pantalla lo explica en una frase. La
  medida y la decisión quedan en `verification.md`.
  - Request: "estudiar un mapa solo con nombres y tamaños, sin abrir ficheros (no debe provocar descargas)"
  - Verify: manual con la unidad real, midiendo la caché y la red antes y después

### Cifras

- **REQ-031** — Un archivo cuenta una sola vez en todas las cifras de la lista, la confirmación y el resultado, aunque dos
  limpiezas elegidas lo contengan. Lo que está dentro de otra limpieza de carpeta elegida no se ejecuta aparte ni sale como fallo;
  si la de fuera falla o no empieza, la de dentro tampoco se da por limpiada. Una herramienta nunca absorbe lo que hay dentro de
  su carpeta, porque no la borra entera: lo de dentro se limpia aparte y se descuenta de su «hasta». Se recalcula al quitar una fila.
  - Request: derived: revisión del plan del 2026-12-14; hallazgo 14, cifras que no cuadran
  - Verify: test `src-tauri/src/ipc/tests/clean.rs`, `src/features/cleanup`

### Entrega

- **REQ-030** — `CHANGELOG.md`, los README, sus capturas y los documentos de `design/` describen la 0.4, y la versión publicada se
  descarga, se comprueba y se instala.
  - Request: "sale con todo"
  - Verify: manual; cmd del flujo de publicación

## Acceptance scenarios

### Scenario: limpiar con una herramienta desconocida

- **Given** un análisis vivo de un disco con carpetas de proyectos y un pnpm que la app no conoce
- **When** la persona marca «Se vuelve a crear solo» y pulsa «Continuar»
- **Then** ve lo que va a la Papelera y lo que queda libre, pnpm aparece en «Falta tu permiso» y el botón limpia el resto

### Scenario: ganar el espacio

- **Given** una limpieza terminada con 60 GB en la Papelera de D:
- **When** pulsa «Vaciar la Papelera…» y confirma las dos veces
- **Then** se vacía solo la de D:, y la app muestra el espacio libre medido

### Scenario: recorrer el mapa

- **Given** los anillos de un disco
- **When** hace doble clic en una carpeta y después pulsa el centro
- **Then** las piezas se mueven al nivel nuevo y vuelven, sin pantalla vacía en ningún momento

### Scenario: volver otro día

- **Given** un análisis guardado de ayer
- **When** abre la app y va a Limpieza
- **Then** ve la Papelera con su tamaño de ahora y «Analizar ahora», no un texto sin salida

## Edge cases and failure behavior

- El análisis cambia o se borra con la confirmación abierta: se vuelve a elegir, con aviso, y no se ejecuta nada.
- Otra limpieza en curso (tarea programada): el botón espera y se activa solo al terminar.
- Permiso cancelado o herramienta cambiada entre permitir y limpiar: queda fuera, con motivo.
- «Detener» en el último elemento: el resultado es el normal, no «Paraste la limpieza».
- Disco sin Papelera o consulta que falla: no se muestra la fila; nunca «0 B».
- Los datos del nivel tardan más que la transición: se mantiene lo que hay y el nivel nuevo entra con fundido al llegar.
- Nombres de archivo largos, con caracteres raros o cientos de miles en una fila: la lista va por tramos y no bloquea la ventana.
- La carpeta de un cambio del historial ya no existe: texto sin enlace.

## Non-functional requirements

- **Seguridad:** siguen en pie las confirmaciones nativas del borrado definitivo, de unidad extraíble, de la Papelera y de
  permisos; la comprobación por elemento antes de borrar; el plan de un solo uso; y solo un análisis vivo puede limpiar. Los comandos
  nuevos reciben ids o letras de disco validadas, nunca rutas.
- **Accesibilidad:** WCAG 2.2 AA; todo el flujo con teclado; el foco va al título al cambiar de paso; las cifras se anuncian sin
  repetir la lista.
- **Rendimiento:** la lista de archivos muestra el primer tramo en menos de 1 s con 200.000 archivos; la app no pasa de 1 GB.
- **Compatibilidad:** los ajustes, permisos, tareas, análisis guardados e historial de la 0.3.2 se leen sin pérdidas.
- **Privacidad:** ninguna conexión nueva desde la app. El enlace del proveedor lo abre el navegador.

## Non-goals

- Limpiar desde un análisis guardado.
- Borrar archivos de la nube o abrir su contenido.
- Vaciar las Papeleras de todos los discos a la vez.
- Recomendar qué borrar más allá de los dos grupos.
- Restaurar desde la app lo enviado a la Papelera: se abre la de Windows.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

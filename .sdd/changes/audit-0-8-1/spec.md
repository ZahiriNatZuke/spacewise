# Specification: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Summary

Cada hallazgo confirmado de la revisión de la 0.8.1 queda corregido con una prueba que falla antes y pasa después, sin
cambiar lo que la app ya hace bien, y sale publicada la 0.9.0. El detalle de cada hallazgo (fichero, línea, escenario)
está en `findings/<parte>.md`; aquí cada requisito cita su clave.

## Requirements

<!-- One block per requirement. Request quotes the literal fragment of the request, or says
"derived: <reason>". Verify starts with one method: test, cmd, manual or review. -->

### Qué se borra (motor de limpieza y reglas)

- **REQ-001** — Un candidato que limpia una herramienta externa y tiene dentro entradas excluidas o protegidas no entra en el plan, ni en la app ni en `spacewise-cli`, y sale con su motivo.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-1)
  - Verify: test candidato `nuget-cache` con exclusión interior: fuera del plan en `src-tauri` y en `crates/cli`
- **REQ-002** — Mandar un duplicado a la Papelera se salta con `KeptCopyMissing` si la copia que se queda cambió de tamaño o de fecha de escritura desde la búsqueda.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-2)
  - Verify: test `crates/cleaner/tests/dupes.rs`: reescribir la copia conservada
- **REQ-003** — La regla `user-temp` conserva las entradas de primer nivel de `%TEMP%` modificadas en las últimas 24 h, en la estimación, en la simulación y al ejecutar, y las cuenta como conservadas.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-5)
  - Verify: test un fichero de ahora se queda y otro de hace dos días sale, a la Papelera y en borrado definitivo
- **REQ-004** — El freno de una tarea desatendida usa como referencia el mayor entre la mediana y lo aprobado en la vista previa vigente.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-3)
  - Verify: test `unattended.rs` con historial de 200 MB y vista previa de 1,5 GB: no se frena
- **REQ-005** — «Liberar espacio» de la nube lista cada carpeta una sola vez por pasada.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-4)
  - Verify: test `PlaceholderFs` que cuenta listados: como mucho uno por carpeta y pasada
- **REQ-006** — La regla de descargas de Steam solo propone `steamapps\downloading\<appid>` cuando no existe `steamapps\appmanifest_<appid>.acf`.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-6)
  - Verify: test con y sin manifiesto
- **REQ-007** — `Code\User\workspaceStorage` es `revisar` y no `regenerates`; la regla de Teams solo alcanza subcarpetas de caché; la de JetBrains solo `caches`, `index`, `log`, `tmp` y `jcef_cache`.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-7)
  - Verify: test del seed: riesgo, `regenerates` y patrones de las tres reglas; `LocalHistory` no coincide
- **REQ-008** — Un candidato que ya no existe o cuya ruta pasa de 260 caracteres no tumba la vista previa: el primero sale en `skipped` con su motivo y el resto se puede limpiar.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-8)
  - Verify: test borrar un candidato tras el análisis; ruta larga con prefijo
- **REQ-009** — Documentos, Escritorio, Imágenes, Vídeos, Música y Descargas se protegen también en la ruta real que da Windows cuando se movieron de sitio.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-9)
  - Verify: test fuente simulada de carpetas conocidas: `D:\Datos\Mis documentos` queda como `UserData`

### Herramientas externas

- **REQ-010** — Un `pnpm.exe` autónomo cuya versión tiene lista de paquete en la tabla solo sale verificado si los ficheros de su carpeta coinciden con ella, y una aprobación manual deja de valer si cambia un fichero de `dist`.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-1)
  - Verify: test `pnpm.exe` conocido con `dist/pnpm.mjs` cambiado: no verificado y sin aprobación
- **REQ-011** — «Detener» durante la verificación impide que la herramienta arranque.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-3)
  - Verify: test verificador doble que cancela dentro de `verify`: el proceso falso nunca arranca
- **REQ-012** — Elegir solo `%LOCALAPPDATA%\pnpm-cache` no lanza `pnpm store prune`: se borra como carpeta y no toca ningún almacén.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-4)
  - Verify: test el plan de `pnpm-cache` no lleva orden de herramienta
- **REQ-013** — Verificar un paquete no copia la tabla de hashes.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-2)
  - Verify: review la tabla va tras `Arc`; las pruebas de `verify.rs` siguen en verde

### Motor de análisis

- **REQ-014** — Un bloque de un análisis guardado con tamaño almacenado 0 o mayor que el tamaño en bruto se rechaza antes de reservar memoria.
  - Request: «solucionar todo lo que hayas encontrado» (SCAN-1)
  - Verify: test `load_limits.rs` alterando cabeceras de bloque: reserva acotada y error, sin pánico
- **REQ-015** — El reanálisis por diario USN no abre carpetas bajo las raíces de `never_enter`: responde `Gap`.
  - Request: «solucionar todo lo que hayas encontrado» (SCAN-2)
  - Verify: test `usn::changes` con una carpeta excluida que cambia: no se lista
- **REQ-016** — Si la rotación del registro de diagnóstico falla, las copias antiguas se conservan y se sigue escribiendo en el fichero actual.
  - Request: «solucionar todo lo que hayas encontrado» (SCAN-3)
  - Verify: test log abierto sin compartir borrado: tras varias escrituras siguen las cuatro copias
- **REQ-017** — Un volumen NTFS con clústeres de 2 MiB se lee por la MFT.
  - Request: «solucionar todo lo que hayas encontrado» (SCAN-4)
  - Verify: test `MftMap::pieces` con clúster de 2 MiB

### Tareas programadas, ayudante y CLI

- **REQ-018** — La app instalada solo corrige o borra las tareas cuyo id está en su `tasks.json` o cuyo CLI ya no existe, y la portable cuenta como rotas las suyas que apuntan a otro CLI.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-1)
  - Verify: test `FakeScheduler`: una tarea ajena con CLI existente queda igual tras el arranque y el borrado
- **REQ-019** — Cerrar la ventana con una limpieza en curso pregunta con un diálogo nativo («Seguir limpiando» o «Parar y cerrar»), y cada regla elevada deja anotado su inicio antes de ejecutarse.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-4, ELEV-2)
  - Verify: test decisión de cierre como función pura; `run_elevated_rules` con doble que falla a mitad deja el inicio
- **REQ-020** — En una tarea programada, una herramienta que acaba con error o cortada cuenta como saltada, con aviso que nombra la regla.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-3)
  - Verify: test `crates/cli/src/tests.rs` con ejecutor que devuelve código 1
- **REQ-021** — Una tarea programada que falla antes de arrancar el motor guarda un resultado `Failed` con su motivo.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-4)
  - Verify: test `settings.json` malformado: hay fichero de resultado
- **REQ-022** — Una tarea programada escribe al empezar un resultado «interrumpida» que el final sustituye.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-5)
  - Verify: test tras empezar y no terminar, `latest_result` devuelve «interrumpida»

### App y comandos

- **REQ-023** — Si la carpeta de un marcador no existe al cargar, se conservan todos los ajustes (exclusiones, avisos, permiso de informes) y solo queda desactivada la regla de ese marcador.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-1)
  - Verify: test fichero con exclusiones y marcador a carpeta ausente
- **REQ-024** — La lista de «elementos pequeños» del mapa se abre con los argumentos que manda la interfaz.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-2)
  - Verify: test Rust con `depth` 1 y `small`; prueba de `Explorer` con un doble que valida como el motor
- **REQ-025** — `list_drives`, `start_scan`, `start_cloud_scan` y `list_saved_scans` no corren en el hilo de la ventana, y recuperar el foco no lanza otra lectura de discos si hay una en curso.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-3)
  - Verify: test los cuatro comandos están declarados `async`; prueba del estado para la lectura en curso
- **REQ-026** — En la portable, «Borrar datos locales» termina de borrar `data\EBWebView` en el arranque siguiente.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-5)
  - Verify: test disposición portable con un fichero bloqueado
- **REQ-027** — Un registro de operaciones con bytes que no son UTF-8 se lee igual: solo se pierde la línea rota.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-6)
  - Verify: test registro que acaba en medio de una letra

### Actualización, instalador y publicación

- **REQ-028** — La app instalada rechaza un instalador cuya firma no nombra el fichero `Spacewise_<versión anunciada>_x64-setup.exe`.
  - Request: «solucionar todo lo que hayas encontrado» (NET-1)
  - Verify: test firma válida de otro instalador con versión anunciada superior: rechazada
- **REQ-029** — Tras aceptar una actualización, el diálogo vuelve con «Descargando…»; la descarga falla si pasa el tope de inactividad; no se instala con una limpieza en curso ni se empieza una limpieza mientras se instala.
  - Request: «solucionar todo lo que hayas encontrado» (NET-2, NET-6, UILOGIC-3)
  - Verify: test diálogo visible con `installUpdate` pendiente; `install_impl` devuelve `Busy` con el bloqueo tomado
- **REQ-030** — Desinstalar con la casilla de borrar datos quita también `%LOCALAPPDATA%\Spacewise`, sin seguir enlaces y nunca en modo actualización.
  - Request: «solucionar todo lo que hayas encontrado» (NET-7)
  - Verify: review del desinstalador y de `check-nsis-exec.mjs`; test de la orden del CLI que borra los datos
- **REQ-031** — El servicio de informes solo acepta lugares de carpetas reales del proyecto y el título del asunto no lleva texto del informe.
  - Request: «solucionar todo lo que hayas encontrado» (NET-3)
  - Verify: test `pnpm test:reports`: un lugar desconocido se rechaza y no aparece en el título
- **REQ-032** — Las comprobaciones de los flujos rechazan `toJSON(secrets)` y `secrets: inherit` en cualquier trabajo, `pull_request_target`, claves entre comillas y pasos en línea, y las versiones exactas se miran en todos los `Cargo.toml`.
  - Request: «solucionar todo lo que hayas encontrado» (NET-4)
  - Verify: test un caso por forma en `check-signing-key.test.mjs` y en `scripts/fixtures/`
- **REQ-033** — Un proceso que muere a mitad del cambio de ejecutables de la portable deja una carpeta que el arranque siguiente completa o deshace.
  - Request: «solucionar todo lo que hayas encontrado» (NET-5)
  - Verify: test `MemFs` que para tras cada cambio de nombre

### Interfaz: funcionamiento

- **REQ-034** — Una preparación de plan pendiente no cambia la pantalla de una limpieza en curso ni arranca una limpieza tras «Volver».
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-1)
  - Verify: test `buildPreview` diferido: «Permitir» + «Limpiar», y «Reintentar» + «Volver»
- **REQ-035** — Editar una tarea programada conserva su disco, que se muestra en el formulario.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-2)
  - Verify: test editar una tarea de `D:` con `C:` elegido: `updateScheduled` recibe `D`
- **REQ-036** — Programar lee todos los candidatos del análisis, no solo los 200 primeros.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-4)
  - Verify: test simulador con 201 candidatos y la regla segura en el último
- **REQ-037** — Al releer discos, la interfaz suelta el análisis de una letra que desapareció o cuya capacidad o etiqueta cambió.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-5)
  - Verify: test del reductor `drives-loaded`
- **REQ-038** — Tras «Borrar datos locales», la lista de herramientas permitidas se vuelve a leer.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-6)
  - Verify: test borrar datos y comprobar la lista vacía
- **REQ-039** — El botón «más» de la lista de archivos solo existe para la consulta vigente.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-7)
  - Verify: test primera página diferida: sin botón «más»
- **REQ-040** — «Volver a medir» la nube conserva el panel con un aviso «Midiendo…».
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-9)
  - Verify: test `getCloudStorage` diferido: la sección sigue
- **REQ-041** — La pantalla de fallo de la interfaz conserva la barra de título con sus botones de ventana.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-10)
  - Verify: test con un hijo que lanza: existe el botón «Cerrar»
- **REQ-042** — Un grupo de duplicados plegado no pinta sus copias y la cuenta de marcadas se hace una vez por grupo.
  - Request: «solucionar todo lo que hayas encontrado» (UILOGIC-8)
  - Verify: test grupo cerrado sin casillas en el DOM

### Accesibilidad e interfaz

- **REQ-043** — El anillo de foco tiene al menos 3:1 de contraste sobre el lateral y la barra de título (normal, hover y elegido) en los dos temas.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-1)
  - Verify: test de tokens que calcula el contraste en claro y oscuro
- **REQ-044** — Con un diálogo abierto, Escape lo cierra y Tab no sale de él aunque el foco haya caído en `body`, y Alt+número no cambia de sección.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-2)
  - Verify: test e2e: clic en el cuerpo, Escape, Tab y Alt+2
- **REQ-045** — El foco pasa a un destino con sentido al empezar un análisis, abrir, guardar o cancelar el formulario de tareas, borrar una tarea, añadir o quitar una exclusión, volver de «elementos pequeños», enviar desde el mapa y quitar una fila de «Revisar limpieza».
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-3)
  - Verify: test e2e con `toBeFocused` en cada caso
- **REQ-046** — El progreso de Duplicados y del mapa de la nube solo se anuncia al cambiar de fase y cada 10 %.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-4)
  - Verify: test el texto de la región viva no cambia entre dos eventos de la misma fase
- **REQ-047** — Un error al guardar en Ajustes sale junto al control que falló, asociado con `aria-describedby` y `aria-invalid`.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-5)
  - Verify: test el aviso es descendiente de la fila de exclusiones
- **REQ-048** — El borde de campos de texto y listas desplegables tiene al menos 3:1 sobre su fondo en los dos temas.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-6)
  - Verify: test de tokens que calcula el contraste
- **REQ-049** — El gráfico de uso del Historial es una sola parada de Tab y se recorre con flechas.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-7)
  - Verify: test un solo elemento con `tabindex=0` en el gráfico
- **REQ-050** — Con el panel de Ayuda abierto, el elemento con foco nunca queda tapado por él.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-8)
  - Verify: test e2e con `elementFromPoint` sobre el elemento enfocado
- **REQ-051** — Historial ofrece «Reintentar» cuando falla la lectura.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-9)
  - Verify: test simulador que falla una vez
- **REQ-052** — Los botones que confirman un borrado usan un único estilo (`btn-danger`), y los botones con aspecto de enlace que van solos miden al menos 24 px de alto.
  - Request: «solucionar todo lo que hayas encontrado» (A11Y-10 y medición real: «Leer la licencia» y «Ver como tabla» miden 10 px)
  - Verify: test `e2e/buttons.spec.ts`

### Textos y documentos

- **REQ-053** — Las cinco guías, los dos README, el modelo de amenazas, la privacidad y los documentos de firma dicen lo que hace la 0.9.0: extraíbles NTFS se limpian solo a la Papelera con confirmación, la red se analiza y no se limpia, hay dos conexiones de red, las tareas guardan rutas, y el nombre del instalador es el publicado.
  - Request: «solucionar todo lo que hayas encontrado» (TEXT-1, TEXT-2, TEXT-6, TEXT-7, TEXT-8)
  - Verify: test que compara el nombre documentado del instalador con el de `make-release-files.mjs`; review del resto contra el código
- **REQ-054** — Ningún aviso de tareas programadas manda a Ajustes: nombran «Limpieza → Programar…» en los cinco idiomas.
  - Request: «solucionar todo lo que hayas encontrado» (TEXT-3)
  - Verify: test ningún texto `task.*` nombra Ajustes
- **REQ-055** — El recorrido y la bienvenida no prometen que todo se recupera: distinguen lo que va a la Papelera de lo que limpian las herramientas y las limpiezas de administrador.
  - Request: «solucionar todo lo que hayas encontrado» (TEXT-4, TEXT-5)
  - Verify: test del guion del recorrido y de los cinco catálogos (`check-i18n-keys.mjs`)
- **REQ-056** — Los resúmenes con varios contadores usan el formato «Borrados: 1 · Conservados: 0 · Con error: 0».
  - Request: «solucionar todo lo que hayas encontrado» (TEXT-9)
  - Verify: test con un solo elemento borrado

### Medición y publicación

- **REQ-057** — `e2e/installed/audit.mjs` corre sobre la app compilada de la 0.9.0 sin errores de consola, sin fallos de axe en claro y oscuro, sin controles sin nombre y sin texto cortado en los cinco idiomas.
  - Request: «revisión exhaustiva en cuanto a interfaz, […] rendimiento y seguridad y accesibilidad»
  - Verify: cmd `node e2e/installed/audit.mjs --app=target/release`
- **REQ-058** — La 0.9.0 está publicada: manifiestos, CHANGELOG y README con la misma versión, etiqueta `v0.9.0`, y sumas y firmas de lo publicado comprobadas.
  - Request: «para liberar una nueva versión»
  - Verify: cmd `check-exact-versions.mjs`, `gh release view v0.9.0`, `verify-signature.mjs` sobre lo descargado

## Acceptance scenarios

### Scenario: exclusión dentro de una caché que limpia una herramienta

- **Given** una exclusión `%USERPROFILE%\.nuget\packages\mipaquete` y un análisis con el candidato `nuget-cache`
- **When** la persona elige `nuget-cache` y abre la vista previa, o una tarea programada lo incluye
- **Then** `dotnet nuget locals` no se ejecuta y el candidato sale fuera del plan con el motivo «contiene rutas que excluiste»

### Scenario: disco externo desconectado al abrir la app

- **Given** ajustes con exclusiones, avisos apagados y un marcador a `E:\Projects`, y `E:` desconectado
- **When** se abre la app y se cambia el tema
- **Then** las exclusiones y los avisos siguen como estaban, y la regla del marcador sale desactivada con su motivo

### Scenario: cerrar a mitad de una limpieza

- **Given** una limpieza de varios elementos en curso
- **When** se pulsa la X o Alt+F4
- **Then** un diálogo nativo pregunta; «Seguir limpiando» deja la ventana, «Parar y cerrar» cancela, espera al elemento en curso y cierra

## Edge cases and failure behavior

- Los cambios en reglas van siempre hacia ofrecer menos: lo que deja de proponerse sigue midiéndose en el mapa.
- En REQ-003, una entrada con fecha futura cuenta como reciente y se conserva.
- En REQ-019, sin limpieza en curso, cerrar no pregunta nada (como hoy).
- En REQ-028, las firmas ya publicadas (con `file:` y sin `version:`) siguen valiendo; una firma sin `file:` se rechaza.
- En REQ-030, si la carpeta de datos es un enlace o una unión, no se sigue: se quita el enlace.

## Non-functional requirements

- Sin dependencias nuevas. Sin `unwrap`/`expect` fuera de pruebas; `unsafe` solo en `ffi`.
- Todo texto nuevo en los cinco catálogos; todo cambio de interfaz visto en tema claro y oscuro.
- Ningún cambio amplía lo que se borra, lo que sale a la red ni lo que corre como administrador.

## Non-goals

- Lo ya decidido por el dueño (lista en `review-brief.md`).
- Las «Dudas» de las entregas que piden UAC real, Narrador u otra PC.
- Repartir el paquete de arranque por idioma (medido: sin efecto apreciable).
- Desplegar el Worker de informes: el código y sus pruebas sí; el despliegue lo confirma el dueño.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

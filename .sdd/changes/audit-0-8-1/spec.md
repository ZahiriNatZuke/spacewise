# Specification: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Summary

Cada hallazgo confirmado de la revisión de la 0.8.1 queda corregido con una prueba que falla antes y pasa después, sin
cambiar lo que la app ya hace bien, y sale publicada la 0.9.0. El detalle de cada hallazgo (fichero, línea, escenario)
está en `findings/<parte>.md`; aquí cada requisito cita su clave.

## Requirements

<!-- One block per requirement. Request quotes the literal fragment of the request, or says
"derived: <reason>". Verify starts with one method: test, cmd, manual or review. -->

### Qué se borra (motor de limpieza y reglas)

- **REQ-001** — Un candidato que limpia una herramienta externa y tiene dentro entradas excluidas o protegidas no entra en el plan, ni en la app ni en `spacewise-cli`, y sale con su motivo: `excluded_inside` si es por una exclusión de la persona, `protected_inside` si es por una zona protegida.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-1)
  - Verify: test candidato `nuget-cache` con exclusión interior y otro con entrada protegida interior: fuera del plan, cada uno con su motivo, en `src-tauri` y en `crates/cli`; cmd en T11, contar en esta PC cuántas cachés de herramientas quedan fuera por `protected_inside`
- **REQ-002** — Mandar un duplicado a la Papelera se salta con `KeptCopyMissing` si la copia que se queda cambió de tamaño o de fecha de escritura desde la búsqueda.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-2)
  - Verify: test `crates/cleaner/tests/dupes.rs`: reescribir la copia conservada
- **REQ-003** — La regla `user-temp` conserva cada entrada de primer nivel de `%TEMP%` que sea reciente y la cuenta como conservada, en la estimación, en la simulación, en la lista de archivos (motivo `recent`) y al ejecutar, donde se vuelve a mirar. Reciente: la mayor entre su fecha de creación y de escritura cae en las últimas 24 h o en el futuro; en una carpeta, también si lo es cualquier cosa de dentro; y siempre que no se pueda leer la fecha.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-5)
  - Verify: test un fichero de ahora, un fichero creado ahora con fecha de escritura antigua, y una carpeta antigua con un fichero nuevo tres niveles abajo se quedan; un fichero y una carpeta de hace dos días salen; por Papelera y por borrado definitivo, y un error de lectura conserva
- **REQ-004** — El freno de una tarea desatendida usa como referencia el mayor entre la mediana y lo aprobado en la vista previa vigente.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-3)
  - Verify: test `unattended.rs` con historial de 200 MB y vista previa de 1,5 GB: no se frena
- **REQ-005** — «Liberar espacio» de la nube lista cada carpeta una sola vez por pasada.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-4)
  - Verify: test `PlaceholderFs` que cuenta listados: como mucho uno por carpeta y pasada
- **REQ-006** — La regla de descargas de Steam solo propone `steamapps\downloading\<appid>` cuando `<appid>` es numérico, `steamapps` se pudo leer y no existe `steamapps\appmanifest_<appid>.acf`; el manifiesto se vuelve a mirar al ejecutar.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-6)
  - Verify: test con y sin manifiesto, carpeta no numérica, `steamapps` ilegible, y manifiesto que aparece entre el análisis y la limpieza
- **REQ-007** — `vscode-cache` sigue siendo `seguro` pero ya no alcanza `Code\User\workspaceStorage`, que pasa a una regla nueva `vscode-workspace-storage` (`revisar`, no `regenerates`); la regla de Teams solo alcanza subcarpetas de caché; la de JetBrains solo `caches`, `index`, `log`, `tmp` y `jcef_cache`. Ningún id de regla existente cambia de riesgo ni de método.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-7)
  - Verify: test del seed: riesgo, `regenerates` y patrones de las cuatro reglas; `LocalHistory` no coincide; un `tasks.json` de la 0.8.1 con `vscode-cache` aprobada se carga entero
- **REQ-008** — Un candidato que ya no existe o cuya ruta pasa de 260 caracteres no tumba la vista previa: el primero sale en `skipped` con su motivo y el resto se puede limpiar.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-8)
  - Verify: test borrar un candidato tras el análisis; ruta larga con prefijo
- **REQ-009** — Documentos, Escritorio, Imágenes, Vídeos, Música y Descargas se protegen también en la ruta real que da Windows cuando se movieron de sitio.
  - Request: «solucionar todo lo que hayas encontrado» (DELETE-9)
  - Verify: test fuente simulada de carpetas conocidas: `D:\Datos\Mis documentos` queda como `UserData`

### Herramientas externas

- **REQ-010** — Un `pnpm.exe` autónomo cuya versión tiene lista de paquete en la tabla solo sale verificado si `pnpm.exe`, los ficheros de esa lista y todo `dist\**` coinciden con ella (lo demás de la carpeta, como `store\` u otros ejecutables, no se lee ni se retiene), y una aprobación manual deja de valer si cambia un fichero de `dist`.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-1)
  - Verify: test `pnpm.exe` conocido con `dist/pnpm.mjs` cambiado: no verificado y sin aprobación; con `store\` y otros ejecutables al lado: verificado y sin leerlos
- **REQ-011** — «Detener» durante la verificación impide que la herramienta arranque.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-3)
  - Verify: test verificador doble que cancela dentro de `verify`: el proceso falso nunca arranca
- **REQ-012** — `%LOCALAPPDATA%\pnpm-cache` sale de `pnpm-store-prune` y pasa a una regla nueva `pnpm-metadata-cache`, `revisar` como hoy y solo a la Papelera, que la borra como carpeta sin lanzar `pnpm` ni tocar ningún almacén; `pnpm-store-prune` conserva su id, su riesgo y su método.
  - Request: «solucionar todo lo que hayas encontrado» (TOOLS-4)
  - Verify: test el plan de `pnpm-metadata-cache` no lleva orden de herramienta y la regla es `revisar`; id, riesgo y método de `pnpm-store-prune` no cambian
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

- **REQ-018** — La app instalada y su desinstalador borran una tarea solo si apunta a su propio CLI o su id está en su `tasks.json`, y corrigen la ruta de una tarea solo si su id está en su `tasks.json`; la portable cuenta como rotas las tareas suyas que apuntan a otro CLI.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-1)
  - Verify: test `FakeScheduler`: una tarea ajena (id fuera de `tasks.json`, otro CLI, exista o no) queda igual tras el arranque, tras «Borrar datos locales» y tras `tasks remove-all`; con `tasks.json` ausente, las que apuntan al CLI propio sí se borran
- **REQ-019** — Cerrar la ventana con una limpieza en curso retiene el cierre y pregunta con un diálogo nativo, abierto fuera del hilo de la ventana («Seguir limpiando» o «Parar y cerrar»); «Parar y cerrar» cancela, espera al elemento en curso y cierra, y si lo que corre es una regla de administrador avisa de que esa terminará sola. Cada regla elevada deja anotado su inicio antes de ejecutarse, con un token que Historial y «lo ya limpiado» no cuentan como limpieza.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-4, ELEV-2)
  - Verify: test decisión de cierre como función pura (sin limpieza no pregunta); `run_elevated_rules` con doble que falla a mitad deja el inicio; el token de inicio no suma en Historial; manual en la app compilada: cerrar con y sin limpieza
- **REQ-020** — En una tarea programada, una herramienta que acaba con error o cortada cuenta como saltada, con aviso que nombra la regla.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-3)
  - Verify: test `crates/cli/src/tests.rs` con ejecutor que devuelve código 1
- **REQ-021** — Una tarea programada que falla antes de arrancar el motor guarda un resultado `Failed` con su motivo.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-4)
  - Verify: test `settings.json` malformado: hay fichero de resultado
- **REQ-022** — Una tarea programada escribe al empezar un resultado `started` que el resultado final sobrescribe en el mismo fichero; la interfaz lo enseña como «en curso» si empezó hace menos que el límite de la tarea (2 h) y como «interrumpida» si hace más, y la app nunca lo marca como visto.
  - Request: «solucionar todo lo que hayas encontrado» (ELEV-5)
  - Verify: test tras empezar y no terminar queda un solo fichero `started`; al terminar, ese mismo fichero lleva el resultado final; «en curso» o «interrumpida» como función pura de la fecha de inicio; ver un `started` no marca visto el final

### App y comandos

- **REQ-023** — Al cargar los ajustes, ningún problema de un marcador (carpeta ausente, dentro de una zona protegida, insegura) descarta el resto: se conservan exclusiones, avisos y permiso de informes, y solo queda desactivada la regla de ese marcador. Un marcador solo se valida de forma estricta cuando se elige con el selector nativo.
  - Request: «solucionar todo lo que hayas encontrado» (IPC-1)
  - Verify: test fichero con exclusiones y marcador a carpeta ausente; y con marcador dentro de un Documentos movido de sitio (REQ-009): en los dos se conservan las exclusiones y `updates_enabled: false`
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
- **REQ-029** — Tras aceptar una actualización, el diálogo vuelve con «Descargando…» y su progreso; la descarga falla si pasa el tope de inactividad; la actualización toma el mismo bloqueo que las limpiezas (normal, de administrador y duplicados) antes de descargar y lo mantiene hasta instalar, desde un hilo propio y no a través de un `await`: con una limpieza en curso responde `Busy` sin preguntar, mientras descarga o instala ninguna limpieza empieza, y cerrar la ventana durante la descarga no enseña el diálogo de limpieza en curso.
  - Request: «solucionar todo lo que hayas encontrado» (NET-2, NET-6, UILOGIC-3)
  - Verify: test diálogo visible con `installUpdate` pendiente y un evento `update://progress`; `install_impl` devuelve `Busy` con el bloqueo tomado; `run_cleanup` devuelve `Busy` con la actualización en marcha; la decisión de cierre distingue limpieza de actualización
- **REQ-030** — Desinstalar con la casilla de borrar datos vacía también `%LOCALAPPDATA%\Spacewise` con la orden `spacewise-cli data clear --yes`, que usa el mismo código que «Borrar datos locales», se niega si la carpeta de datos es un enlace o si el CLI es de una copia portable, y se llama después de comprobar que la app está cerrada y de `tasks remove-all`, nunca en modo actualización.
  - Request: «solucionar todo lo que hayas encontrado» (NET-7)
  - Verify: test de la orden del CLI (borra, se niega con raíz enlazada, se niega en portable); review del orden en `installer.nsi` y de `check-nsis-exec.mjs`. La desinstalación real no se ejecuta en esta PC: borraría los datos del dueño
- **REQ-031** — El título de un asunto del servicio de informes no lleva texto del informe (solo el tipo y 8 cifras de la huella); el lugar va dentro del bloque de código y solo se acepta si es de una carpeta real del proyecto o de la forma `dep:<crate>`.
  - Request: «solucionar todo lo que hayas encontrado» (NET-3)
  - Verify: test `pnpm test:reports`: un lugar de carpeta desconocida se rechaza, `dep:<crate>` se acepta, y ninguno aparece en el título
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
- **Then** `dotnet nuget locals` no se ejecuta y el candidato sale fuera del plan con el motivo `excluded_inside` («contiene rutas que excluiste»)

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
- En REQ-030, si la carpeta de datos es un enlace o una unión, no se sigue ni se borra nada: la orden se niega, como hace hoy «Borrar datos locales».
- En REQ-022, una versión anterior no entiende `started`: no hay vuelta a una versión anterior (el actualizador nunca baja de versión).
- En REQ-025 y REQ-019, la unidad de red caída y el cierre con una limpieza de administrador real (UAC) no se pueden provocar en esta PC: quedan sin probar y se dice en `verification.md`.

## Non-functional requirements

- Sin dependencias nuevas. Sin `unwrap`/`expect` fuera de pruebas; `unsafe` solo en `ffi`.
- Todo texto nuevo en los cinco catálogos; todo cambio de interfaz visto en tema claro y oscuro.
- Ningún cambio amplía lo que se borra, lo que sale a la red ni lo que corre como administrador. Única excepción declarada: `pnpm-metadata-cache` (REQ-012) manda a la Papelera la carpeta que la pantalla ya enseñaba como lo que se limpia, en vez de lanzar `pnpm store prune` sobre un almacén que la persona no eligió; sigue siendo `revisar`, sin marcar de entrada y fuera de las limpiezas programadas, como hoy.

## Non-goals

- Lo ya decidido por el dueño (lista en `review-brief.md`).
- Las «Dudas» de las entregas que piden UAC real, Narrador u otra PC.
- Repartir el paquete de arranque por idioma (medido: sin efecto apreciable).
- Desplegar el Worker de informes: el código y sus pruebas sí; el despliegue lo confirma el dueño.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

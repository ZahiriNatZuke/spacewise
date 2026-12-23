# Hallazgos: la app Tauri y su superficie de comandos

Revisado: `src-tauri/src/ipc/` (sin `tests.rs`), `main.rs`, `state.rs`, `settings.rs`, `data_dir.rs`, `shell_open.rs`, `native_confirm.rs`, `window.rs`, `appearance.rs`, `placement.rs`, `platform.rs`, `logging.rs` y `cleanup.rs` (parcial), `single_instance.rs`, `webview2.rs`, `ffi/`, capacidades, `tauri.conf.json`, `build.rs`, `index.html`. No revisado: `ffi/taskbar_icon.rs` y el resto de `cleanup.rs`, `logging.rs` y `src-tauri/src/cloud.rs`, solo vistos por encima; los TOML autogenerados de `permissions/` solo por nombre. Todo es lectura de código: no se ejecutó nada.

## Hallazgos

### IPC-1 · alta · funcionamiento
**Si falta la carpeta de un marcador, se descartan todos los ajustes, incluidas las exclusiones**
- Dónde: `src-tauri/src/settings.rs:220-253` (`validate`), `:258-263` y `:322` (`load`); `crates/rules/src/resolve.rs:412-417` (`MarkerPathMissing`)
- Qué pasa: al arrancar, `load` valida los marcadores y exige que su carpeta exista. Si no existe, no se descarta solo ese marcador: se usan los valores por defecto de todo el fichero.
- Escenario: «Proyectos» apunta a `E:\Projects`, en un disco externo o cifrado. Se abre la app con ese disco desconectado, o tras renombrar la carpeta. Quedan en memoria exclusiones vacías (las carpetas que la persona protegió vuelven a proponerse para limpiar), avisos de actualización encendidos aunque estuvieran apagados, permiso de informes en «preguntar», y tema y material por defecto. El siguiente cambio en Ajustes escribe esos valores encima; el original solo queda en `settings.json.bak`. Con la app abierta, desconectar el disco hace fallar cualquier guardado de Ajustes que conserve el marcador.
- Arreglo propuesto: tratar `MarkerPathMissing` como marcador no disponible (se conserva el valor y la regla queda desactivada, cosa que el resolver ya hace) y rechazar solo lo inseguro. Exigir que exista solo al elegir la carpeta. Prueba: fichero con exclusiones y marcador a una carpeta ausente; se conservan las exclusiones y `updates_enabled: false`. El caso `D:\\NoExiste` de `invalid_markers_are_rejected_with_reason` fija hoy el comportamiento contrario y habría que cambiarlo.
- Confianza: alta

### IPC-2 · media · funcionamiento
**La lista de «elementos pequeños» del mapa pide una profundidad que el motor rechaza**
- Dónde: `src/features/explorer/Explorer.tsx:329`, `src-tauri/src/ipc/read.rs:508-510`, `src-tauri/src/ipc/validate.rs:17`
- Qué pasa: la interfaz llama a `getNode(scanId, id, 1, true)`; el motor valida `depth` entre 3 y 8 antes de mirar `small`, y contesta `InvalidArgument`.
- Escenario: en Explorar, abrir un bloque «elementos pequeños»: la lista sale siempre como error.
- Arreglo propuesto: no mandar `depth` con `small` (el motor no la usa en ese caso) o no validarla cuando `small` es cierto. Prueba en Rust con los mismos argumentos que manda la interfaz.
- Por qué no lo ven las pruebas: `Explorer.test.tsx:46-68` usa un doble propio que no valida y además espera los argumentos `(7, 1, 1, true)`. El simulador `src/ipc/mock.ts:1314` sí rechaza la profundidad 1, igual que el motor.
- Confianza: alta por lectura de los dos lados; no se probó en la app

### IPC-3 · media · rendimiento
**La lista de discos se lee en el hilo de la ventana, también cada vez que la ventana recupera el foco**
- Dónde: `src-tauri/src/ipc/commands.rs:69-81`, `:84-91`, `:125-128` (`list_drives`, `start_scan`, `start_cloud_scan`, `list_saved_scans`, sin `async`); `crates/scanner/src/volumes.rs:209-231`; `src/app/state.tsx:869-897`; `src-tauri/src/ipc/cleaned.rs:162-176`
- Qué pasa: un comando de Tauri sin `async` corre en el hilo principal. Estos recorren todas las unidades y llaman a `GetDiskFreeSpaceExW` en cada una, también en las de red. `list_saved_scans` además vuelve a enumerarlas por cada disco con análisis guardado y relee el registro de operaciones (hasta 5 ficheros de 10 MB).
- Escenario: hay una unidad de red asignada y el servidor está apagado o la VPN caída. Al abrir la app, y cada vez que se vuelve a su ventana, el hilo principal espera a que Windows dé por perdida la unidad: la ventana no se mueve ni responde mientras tanto.
- Arreglo propuesto: pasar los cuatro a `#[tauri::command(async)]`, enumerar una sola vez en `list_saved_scans` y no lanzar otra lectura al recuperar el foco si hay una en curso. Prueba: que esos comandos estén declarados `async`; a mano, con una unidad asignada a un servidor apagado.
- Confianza: media (el bloqueo se deduce del código; falta medir cuánto espera Windows)

### IPC-4 · media · funcionamiento
**Cerrar la ventana durante una limpieza la corta sin avisar y puede dejar un borrado sin anotar**
- Dónde: `src-tauri/src/window.rs:226-258` (`CloseRequested` solo guarda la posición), `src/app/TitleBar.tsx:152`; `crates/cleaner/src/engine.rs:370-400` y `:456` (la línea del registro se escribe después de ejecutar el elemento)
- Qué pasa: ni el motor ni la interfaz miran si hay una limpieza en curso al cerrar. El proceso termina con el elemento a medias.
- Escenario: limpieza de varias carpetas grandes; se pulsa la X o Alt+F4. Lo que se estaba borrando queda a medias, lo demás no se limpia, no hay informe y ese elemento no sale en el Historial aunque parte ya no esté.
- Arreglo propuesto: en `CloseRequested`, si `cleanup_run` está ocupado, llamar a `prevent_close`, preguntar con un diálogo nativo («Seguir limpiando» o «Parar y cerrar»), cancelar y cerrar al terminar el elemento en curso. Prueba de la decisión como función pura.
- Confianza: alta en que no hay aviso ni espera; media en el efecto exacto, que no se probó

### IPC-5 · baja · funcionamiento
**En la portable, «Borrar datos locales» no termina de borrar el perfil de WebView2**
- Dónde: `src-tauri/src/data_dir.rs:63-81`, `:85-97`, `:143-145`; `src-tauri/src/ipc/app.rs:384-393`
- Qué pasa: en la instalada, lo que WebView2 tiene bloqueado se apunta y se borra en el siguiente arranque. En la portable `webview_profile_dir()` da `None`, así que no se apunta nada, aunque su perfil está en `data\EBWebView` y la ventana lo tiene abierto.
- Escenario: portable, Ajustes, «Borrar datos locales»: la app dice que hubo ficheros que no se pudieron borrar, y siguen ahí tras reiniciar. El requisito REQ-049 dice que en la portable ese perfil se borra con la carpeta.
- Arreglo propuesto: dejar también el marcador en la portable y borrar `data\EBWebView` al arrancar, antes de crear la ventana. Prueba como la de la instalada, con la disposición portable y un fichero bloqueado.
- Confianza: alta en que falta el segundo intento; media en qué ficheros quedan, que no se probó

### IPC-6 · baja · funcionamiento
**Un solo carácter roto en el registro de operaciones oculta el fichero entero**
- Dónde: `src-tauri/src/ipc/clean.rs:1397-1403` (`read_log_file`), usado en `:1434-1441`, `oplog.rs:193-196` y `cleaned.rs:174-177`; `crates/cleaner/src/oplog.rs:189-192`
- Qué pasa: se lee con `read_to_string`, que falla con cualquier byte que no sea UTF-8 válido, y el fallo se trata como «no hay fichero», sin aviso.
- Escenario: el disco se llena mientras se anota una ruta con tilde y la línea queda cortada a mitad de la letra. Desde entonces hasta 10 MB de historial no salen en pantalla, la exportación sale incompleta sin decirlo y lo ya limpiado vuelve a ofrecerse.
- Arreglo propuesto: leer bytes y convertir con `String::from_utf8_lossy`; las líneas rotas ya se saltan al interpretar el JSON. Prueba con un registro que acaba en medio de una letra.
- Confianza: alta en la lectura; el corte exacto es poco frecuente

## Dudas (sin confirmar)
- Los comandos `async` con cuerpo síncrono ocupan un hilo del grupo de Tauri hasta acabar (diálogos, limpieza, duplicados). En un equipo de dos núcleos, limpiar y buscar duplicados a la vez podría dejar en espera Ajustes e Historial. Falta confirmar cuántos hilos crea Tauri y probarlo.
- Los diálogos nativos no usan `TDF_SIZE_TO_CONTENT` (`ffi/dialogs.rs:171`): habría que ver si Windows recorta con puntos suspensivos una ruta muy larga en el modo experto.
- `run_cleanup` consulta la Papelera antes y después de cada elemento (`clean.rs:976-992`): con una Papelera enorme podría alargar la limpieza. Sin medir.
- `run_free_up` nombra solo la primera cuenta aunque se elijan carpetas de dos (`ipc/cloud.rs:230-236`).

## Lo que está bien (máximo 5 líneas)
- Ningún comando de limpieza o apertura recibe rutas ni URI; los enlaces y las páginas de Configuración salen de listas cerradas. Las carpetas de marcadores que manda la página solo valen si ya estaban guardadas.
- Un id de análisis viejo no apunta a otro árbol: los ids no se repiten y las limpiezas exigen el análisis vivo. Al cambiar exclusiones se anulan los planes.
- Los textos de disco o red que entran en los diálogos revisados pasan por `untrusted_text`, y «Cancelar» es el botón por defecto.
- La política de contenido no permite conexiones remotas, y la navegación y las ventanas nuevas están bloqueadas.
- Ajustes y posición de ventana se escriben de forma atómica; la ventana siempre cabe en una pantalla que exista.

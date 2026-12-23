# Hallazgos: la frontera de privilegios (ayudante elevado, tareas programadas y CLI)

Revisado: `crates/helper/src` entera (con `ffi/`), `src-tauri/src/helper_client.rs`, `src-tauri/src/ipc/elevated.rs`, `crates/scheduler/src` (salvo `fake.rs`), `src-tauri/src/scheduled_ipc.rs`, `crates/cli/src` (salvo `tests.rs`), `crates/rules/src/elevated.rs`, `crates/cleaner/src/closed_folder.rs` y `ffi/acl.rs`, `src-tauri/nsis/hooks.nsh`. Del modelo de amenazas, la sección F9 y F6-11.

## Hallazgos

### ELEV-1 · Media · funcionamiento
**Abrir (o desinstalar) la versión instalada rompe las tareas programadas de una copia portable del mismo usuario**
- Dónde: `crates/scheduler/src/scheduler.rs:123-144` (`correct_cli_paths`), llamada desde `src-tauri/src/main.rs` (arranque) y `src-tauri/src/scheduled_ipc.rs:848-877`; `src-tauri/nsis/hooks.nsh` (`tasks remove-all`); `crates/scheduler/src/real.rs:149-181`
- Qué pasa: instalada y portable comparten la carpeta `\Spacewise\<SID>\`. La portable solo toca las tareas que apuntan a su CLI (`src-tauri/src/ipc/app.rs`, `remove_portable_tasks`), pero la instalada reescribe toda tarea cuyo CLI no sea el suyo, y su desinstalador las borra todas.
- Escenario: portable en `D:\Tools\Spacewise` con su `data\` y una tarea creada; se abre la app instalada. La tarea pasa a lanzar el CLI instalado, que lee otro `tasks.json`, no encuentra el id y acaba en `Invalid`. La portable no avisa: `get_stale_tasks` solo mira si el CLI al que apunta existe, y el instalado existe.
- Arreglo propuesto: que la instalada solo corrija o borre las tareas cuyo id esté en su `tasks.json` (o cuyo CLI ya no exista); y que la portable cuente como rotas las tareas suyas que apuntan a otro CLI. Prueba con `FakeScheduler`: una tarea ajena con CLI existente queda igual tras `correct_at_startup` y tras el borrado.
- Confianza: alta (leído en el código; no ejecutado)

### ELEV-2 · Media · funcionamiento
**Cerrar la app durante una limpieza de administrador no avisa: el ayudante sigue solo y nada queda anotado**
- Dónde: `src-tauri/src/window.rs:226-256` (`CloseRequested` solo guarda la posición); `crates/helper/src/serve.rs:168-187,212` (el corte de la tubería cancela los análisis, pero `run_rule` no recibe la cancelación); `src-tauri/src/ipc/elevated.rs:189-197` (el registro se escribe después de la respuesta); `src/app/TitleBar.tsx:152`
- Qué pasa: al cerrar la ventana muere el proceso de la app. La regla en curso (DISM tiene un límite de 180 min, `crates/helper/src/rules.rs:551-561`) sigue como administrador hasta acabar, y las demás reglas elegidas no se ejecutan. El registro de operaciones no recoge lo borrado, y el mutex de limpieza se suelta, así que otra limpieza puede empezar a la vez.
- Escenario: elegir «WinSxS» y otra regla, aceptar la UAC y cerrar la ventana al minuto. DISM continúa sin ventana y, al reabrir, no hay rastro de la operación. Contradice el comentario de `serve.rs:168` («nothing keeps running with admin for nobody»).
- Arreglo propuesto: con una limpieza en curso, retener `CloseRequested` y preguntar o esperar; y anotar en el registro un inicio por regla antes de `run_rule`. No matar DISM a la mitad. Prueba: `run_elevated_rules` con un doble que falla a mitad deja anotado el inicio.
- Confianza: alta en el código; media en el efecto exacto (falta probarlo con la app)

### ELEV-3 · Baja · funcionamiento
**Una herramienta que falla en una tarea programada se cuenta como elemento limpiado, sin aviso**
- Dónde: `crates/cli/src/scheduled.rs:369-388` (`CommandRan { .. }` cuenta como hecho sin mirar `exit_code` ni `timed_out`); `crates/cli/src/clean.rs:98-102` sí los distingue para los bytes
- Qué pasa: `items_done` sube aunque la orden acabe con error o se corte por tiempo, y no se añade nada a `warnings`. El propio motor llama a ese caso `command_ran:error` (`crates/cleaner/src/dry_run.rs:214-218`).
- Escenario: tarea «limpiar» solo con `npm-cache`; `npm cache clean --force` sale con código 1. Notificación y app dicen «Se movieron 0 B a la Papelera (elementos: 1)».
- Arreglo propuesto: contar como hecho solo `exit_code == Some(0)` sin corte; si no, sumar a saltados y añadir un aviso con la regla. Prueba en `crates/cli/src/tests.rs` con un ejecutor que devuelva código 1 (hoy solo se prueba el caso bueno).
- Confianza: alta

### ELEV-4 · Baja · funcionamiento
**Una tarea programada que falla antes de arrancar el motor no deja resultado ni notificación**
- Dónde: `crates/cli/src/main.rs:178-185` (`Err(e) => fail(&e)`), `crates/cli/src/services.rs:104-119`, `crates/rules/src/resolve.rs:180-192`
- Qué pasa: si `with_system` falla (ajustes ilegibles, mutex, hilo de la Papelera), el error solo va a stderr, que con el Programador no existe. `run_task` no llega a ejecutarse, así que no hay fichero de resultado. El caso gemelo de argumentos mal escritos sí se cubrió (`record_usage_failure`, T23 B1).
- Escenario: `settings.json` queda malformado. No limpiar es lo correcto, pero la tarea falla cada día y la app sigue enseñando el último resultado bueno.
- Arreglo propuesto: en ese `Err`, guardar un `TaskResult` `Failed` con el motivo y notificar. Prueba en `crates/cli/tests` con un `settings.json` malformado.
- Confianza: alta

### ELEV-5 · Baja · funcionamiento
**Una ejecución programada que Windows corta (batería o límite de 2 h) no deja rastro en la app**
- Dónde: `crates/scheduler/src/definition.rs:161-163` (`PT2H`, `stop_if_going_on_batteries: true`); `crates/cli/src/scheduled.rs:88-134,167-178` (el resultado solo se escribe al final)
- Qué pasa: Windows termina el proceso y no se escribe resultado ni notificación; tampoco se guarda el historial del freno. En el registro quedan solo los elementos ya hechos.
- Escenario: portátil enchufado, empieza la tarea y se desenchufa a mitad: parte ya está en la Papelera y la app muestra el resultado de la vez anterior.
- Arreglo propuesto: escribir al empezar un resultado provisional «interrumpida» que `finish` sustituya. Prueba: tras empezar y no terminar, `latest_result` devuelve «interrumpida».
- Confianza: media (leído en el código; falta provocar el corte real)

## Dudas (sin confirmar)
- `closed_to_others` mira la carpeta y el fichero, no las carpetas de encima. Con una carpeta madre donde otra cuenta tenga «eliminar subcarpetas» y la de la app con permisos propios, se podría cambiar la carpeta entera bajo una tarea programada. En el ayudante lo tapa `hold`. Pide una ACL poco común.
- `RunConfig::max_time` es de 90 min por herramienta y la tarea entera tiene 2 h: con dos herramientas lentas se pasaría el límite (ver ELEV-5).
- `validate_cli_path` admite `%` en la ruta y el Programador expande variables en `<Command>`: una carpeta portable con `%NOMBRE%` literal podría dejar la tarea apuntando a otro sitio. Falta probarlo.
- Cancelar un análisis elevado puede tardar unos 2 s de más: `Session::drop` espera al ayudante, que quizá sigue bloqueado escribiendo en la tubería. Falta medirlo.

## Lo que está bien
- No encontré un camino de elevación: tubería con nombre aleatorio, una instancia, ACL de un solo SID y PID comprobado en los dos extremos.
- Protocolo cerrado, con topes de longitud y memoria que crece con lo recibido; alcance fijado en la línea de comandos y cada regla una sola vez.
- El ayudante no usa el entorno heredado para sus rutas; las herramientas corren desde System32 con entorno propio y `TEMP` privado.
- XML de tareas generado de valores tipados y escapados; al leerlo se exigen una sola acción, el SID propio y los argumentos exactos.
- `HKCU` manipulado solo sirve para desactivar las tareas: la ruta tiene que coincidir con la carpeta del ejecutable en marcha.

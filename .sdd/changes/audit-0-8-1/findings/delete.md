# Hallazgos: qué se borra y cómo (motor de limpieza y reglas)

Revisado: `crates/rules/src/` completo (también `ffi/`), un resumen por programa de todos los patrones del seed, y en `crates/cleaner/src/`: `engine`, `revalidate`, `delete`, `walk_delete`, `recycle`, `recycle_bin`, `decide`, `manual`, `dupes`, `dehydrate`, `dry_run`, `plan`, `unattended`, `scheduled_store`, `data_dir`, `lock`, `oplog`, `win_names`, `closed_folder`, `syncroots` (casi todo) y de `ffi/`: `dispose`, `shell_recycle`, `file_info`, `cfapi`, `acl`, y partes de `mutex` y `recycle_probe`. Contrastado con quien los llama en `crates/cli/src` y `src-tauri/src/ipc`. No revisado: `live`, `texts`, `language`, `env` (sin borrado; no se leyeron), `ffi/data_dir`, `ffi/registry`, `ffi/trust`, `ffi/cng` por dentro (solo sus usos), y nada se ejecutó: todo es lectura de código.

## Hallazgos

### DELETE-1 · Alta · seguridad
**Una herramienta externa vacía también lo que la persona excluyó dentro de su carpeta**
- Dónde: `crates/rules/src/exclusions.rs:866-878` (marca el candidato, no distingue `Method::Command`), `src-tauri/src/ipc/clean.rs:640-650` y `:680-741`, `crates/cli/src/plan.rs:239-296`, `crates/cleaner/src/engine.rs:433-441`
- Qué pasa: si la exclusión está dentro de la carpeta de una regla que lanza una herramienta, el candidato queda con `excluded_entries` y su cifra baja, pero la orden se ejecuta entera. La herramienta no sabe de exclusiones y ni el plan ni el motor lo frenan. Lo mismo vale para una entrada protegida interior (`protected_entries`). La limpieza con administrador sí se niega en ese caso (`src-tauri/src/ipc/elevated.rs:270-305`).
- Escenario: excluir `%USERPROFILE%\.nuget\packages\mipaquete`, analizar y limpiar «nuget-cache». Se ejecuta `dotnet nuget locals all --clear` y borra también `mipaquete`, sin Papelera. Igual en la limpieza programada. La propia lista de archivos de la revisión le promete «excluido por ti: no se borra» (`src/i18n/es.json:639`). `**\nombre` afecta igual a `uv`, `npm`, `yarn` y `pip`, según lo que borre cada orden.
- Arreglo propuesto: rechazar (o dejar fuera con motivo visible) todo candidato `Method::Command` con entradas excluidas o protegidas dentro, en la app y en la CLI, recalculado con las exclusiones guardadas en ese momento. Prueba: candidato de `nuget-cache` con exclusión interior no entra en el plan.
- Confianza: alta

### DELETE-2 · Alta · seguridad
**La copia que se queda de un duplicado solo se comprueba por identidad, no por contenido**
- Dónde: `crates/cleaner/src/manual.rs:494-509`, `crates/cleaner/src/dupes.rs:635-641`
- Qué pasa: de la copia que se borra se comprueban identidad, tamaño y fecha; de la que se queda, solo `(volumen, FileId)`. Un fichero modificado en su sitio conserva su FileId, así que cuenta como copia válida aunque ya no sea igual. `SkipReason::KeptCopyMissing` dice «gone or changed», pero «changed» no se mira.
- Escenario: buscar duplicados, abrir y guardar cambios (o truncar) en la copia A con un programa que escribe en el mismo fichero, volver y mandar B a la Papelera conservando A. B se va siendo el último ejemplar del contenido original. Se recupera solo mientras siga en la Papelera.
- Arreglo propuesto: guardar en `keep` también tamaño y `LastWriteTime` del análisis y exigirlos. Prueba en `crates/cleaner/tests/dupes.rs`: reescribir la copia conservada y esperar `KeptCopyMissing`.
- Confianza: alta

### DELETE-3 · Media · funcionamiento
**Volver a aprobar una tarea no la libera del freno: la mediana antigua manda para siempre**
- Dónde: `crates/cleaner/src/unattended.rs:229-243`, `crates/cli/src/scheduled.rs:384-391`; en la app no hay nada que toque `history.json`
- Qué pasa: con historial, la referencia es la mediana y `preview_bytes` (lo recién aprobado) no se mira. Una regla frenada no se ejecuta ni apunta nada, así que su mediana no cambia.
- Escenario: una caché con mediana de 200 MB acumula 1,5 GB. La tarea la salta. La persona vuelve a guardar la tarea aprobando 1,5 GB; la siguiente ejecución la salta otra vez, y así siempre mientras no baje de tamaño por otra vía.
- Arreglo propuesto: usar como referencia el mayor entre la mediana y `preview_bytes` de la aprobación vigente. Prueba en `unattended.rs` con historial de 200 MB y vista previa de 1,5 GB.
- Confianza: alta

### DELETE-4 · Media · rendimiento
**«Liberar espacio» de la nube lista la carpeta entera por cada fichero**
- Dónde: `crates/cleaner/src/dehydrate.rs:321`, `:343-365` y `:387-404`; `crates/cleaner/src/ffi/cfapi.rs` (`list_folder`)
- Qué pasa: `SystemPlaceholderFs::listed` abre y lista la carpeta padre completa para encontrar un nombre, y se llama una vez por fichero al pedirlo, otra en `freed_bytes` y otra en `pending`. El coste es cuadrático con los ficheros de la carpeta.
- Escenario: una carpeta de OneDrive con 20 000 fotos supone 20 000 listados de 20 000 entradas (400 millones) por pasada.
- Arreglo propuesto: para la cuenta final, listar cada carpeta una vez; antes de cambiar atributos, leer solo esa entrada sin abrir datos. Prueba con un `PlaceholderFs` que cuente listados.
- Confianza: alta

### DELETE-5 · Alta · funcionamiento
**«Temporales de usuario» se lleva también lo recién creado: el límite de un día no existe**
- Dónde: `docs/rules/disk-rules-seed.json:302-318` (texto y nota), `crates/rules/src/candidates.rs:326-385`, `crates/cleaner/src/walk_delete.rs:190-300`, `crates/cleaner/src/recycle.rs:334-404`
- Qué pasa: la regla dice «archivos temporales sin usar» y su nota pide «solo lo no usado y con más de 1 día». Ningún paso mira fechas: sale todo lo que no esté abierto con bloqueo. Es `seguro`, sale marcada, admite borrado definitivo y limpieza programada. La revisión T19 ya lo anotó (H2 de `security-review-t19.md:14`) y se cerró arreglando solo la otra mitad, la raíz de `%TEMP%`.
- Escenario: un instalador extrae sus ficheros en `%TEMP%` y espera un reinicio o un clic, o un programa deja ahí un adjunto abierto sin bloquearlo. Se limpia y el instalador falla o el trabajo se pierde; con borrado definitivo, sin vuelta atrás.
- Arreglo propuesto: conservar las entradas de primer nivel modificadas en las últimas 24 h (en estimación, simulación y ejecución) y contarlas como conservadas. Prueba: un fichero de ahora se queda y otro de hace dos días sale, por las dos vías.
- Confianza: alta

### DELETE-6 · Media · funcionamiento
**«Descargas de Steam a medias» borra también las que están en curso**
- Dónde: `docs/rules/disk-rules-seed.json:803-820`; no hay ninguna mención a `appmanifest` en el código fuera de una prueba
- Qué pasa: el texto dice que son descargas «que ya no tienen un juego asociado» y la nota pide comprobar el manifiesto y que Steam esté cerrado. El patrón es la carpeta `steamapps\downloading` entera y no se comprueba ni lo uno ni lo otro.
- Escenario: una descarga de 80 GB en pausa, con su juego en la biblioteca. La persona acepta porque lee «sueltas» y el progreso va a la Papelera (no cabe en muchas) o Steam se queda con la descarga rota.
- Arreglo propuesto: proponer solo `downloading\<appid>` sin `appmanifest_<appid>.acf` al lado, o cambiar el texto en los cinco idiomas. Prueba con y sin manifiesto.
- Confianza: alta

### DELETE-7 · Media · funcionamiento
**Tres reglas de «caché» incluyen datos que no se regeneran**
- Dónde: `docs/rules/disk-rules-seed.json:642-657` (JetBrains), `:660-678` (VS Code), `:681-700` (Teams)
- Qué pasa: (a) `%LOCALAPPDATA%\JetBrains\*20*` contiene `LocalHistory`, el historial local de cambios; el texto solo habla de reindexar. (b) `MSTeams_8wekyb3d8bbwe\LocalCache` es el perfil completo del Teams nuevo, con los fondos subidos por la persona; el texto habla de «imágenes y archivos temporales». (c) `Code\User\workspaceStorage` guarda estado e historiales de chat; el texto lo avisa, pero la regla es `seguro` + `regenerates`. (b) y (c) salen marcadas y admiten borrado definitivo y limpieza programada; (a) es `revisar` y solo va a la Papelera.
- Escenario: aceptar lo marcado con borrado definitivo y perder los historiales de chat de VS Code y los fondos propios de Teams.
- Arreglo propuesto: sacar `workspaceStorage` a una regla `revisar` con `regenerates: false`; limitar Teams a sus subcarpetas de caché; excluir `LocalHistory` o decirlo en el texto.
- Confianza: media (alcance de los patrones leído en el seed; el contenido de esas carpetas sale de conocimiento de esos programas, falta mirarlo en una PC con Teams y JetBrains)

### DELETE-8 · Media · funcionamiento
**Un solo elemento que ya no existe tumba toda la vista previa**
- Dónde: `src-tauri/src/ipc/clean.rs:731-749` y `:603-610`; `crates/cleaner/src/plan.rs:215-228`
- Qué pasa: si no se puede leer la identidad de un candidato, `build_preview` devuelve error y no abre nada. El mensaje no dice cuál es. La CLI sí lo salta con aviso (`crates/cli/src/plan.rs:311-317`), y la app ya salta las herramientas ausentes. Además `add_file_probing` lee los atributos sin el prefijo `\\?\`, así que una ruta de más de 260 caracteres también falla.
- Escenario: analizar, borrar a mano un `node_modules`, elegir veinte limpiezas con esa entre ellas y continuar: «no se pudo leer un elemento de la vista previa», y las otras diecinueve no se pueden limpiar hasta adivinar cuál quitar o volver a analizar.
- Arreglo propuesto: pasarlo a `skipped` con motivo propio y usar la ruta con prefijo. Prueba: borrar un candidato tras el análisis y comprobar que la vista previa abre con el resto.
- Confianza: alta

### DELETE-9 · Media · seguridad
**Las carpetas personales movidas de sitio no cuentan como personales**
- Dónde: `crates/rules/src/protected.rs:263-268` y `:311-316`
- Qué pasa: Documentos, Escritorio, Imágenes, Vídeos, Música y Descargas se protegen solo como `%USERPROFILE%\<nombre>` o `X:\<nombre>` en inglés. No se pregunta a Windows dónde están (`SHGetKnownFolderPath`, que el proyecto ya usa para otras carpetas).
- Escenario: Documentos movido a `D:\Datos\Mis documentos` desde sus Propiedades. En Duplicados, sus copias se pueden mandar a la Papelera sin modo experto, y no salen con candado.
- Arreglo propuesto: añadir al construir la lista las rutas reales de las carpetas conocidas como `UserData`, además de las actuales. Prueba con una fuente simulada.
- Confianza: alta

## Dudas (sin confirmar)
- `game-pso-libs` incluye `PSPC_SDK` de Sony entero: no pude comprobar que solo guarde sombreadores.
- Una exclusión cuya variable no existe en la PC no protege nada y nadie lee `ExclusionSet::unresolved()`; no encontré un caso real en que eso pierda datos.
- `win_names::is_reserved` no contempla `COM¹`, `CONIN$` ni `NUL .txt`; lo esperable es que el shell falle, no que borre otra cosa.
- `has_protected_or_cloud` se repite por nivel (`recycle.rs:376-377`): coste entradas × profundidad. Ya aceptado en T19 (H11).

## Lo que está bien (máximo 5 líneas)
- El borrado definitivo va por handle relativo al padre, sin seguir enlaces, y comprueba la lista protegida dos veces por entrada.
- La revalidación compara volumen, FileId y ruta final; la carrera que queda antes del shell está aceptada (T19, H10).
- El sumidero de `IFileOperation` cancela lo que Windows iba a borrar sin Papelera, y se verifica dónde acabó.
- La mediana con pocos datos no divide por cero y sin referencia falla cerrado; los almacenes se escriben con temporal, `sync_all` y renombrado.
- La limpieza con administrador sí rechaza reglas que alcancen una exclusión.

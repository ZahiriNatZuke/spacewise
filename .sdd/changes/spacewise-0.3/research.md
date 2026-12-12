# Research: Spacewise 0.3.0

Fuentes: código de `main` en 7b662ba, `.sdd/changes/spacewise-mvp/` (spec, plan, threat model), la nota del
vault `projects/spacewise/overview.md` y los mensajes del usuario del 2026-12-12.

## Peticiones del usuario (2026-12-12)

- 13:13 — fallos de la 0.2.0 y «no permite explorar los resultados del último scan».
- 13:34 — «cuando tú lo abras tengas … la visualización del último scan que se le hizo a cada uno de los
  discos, y sobre ese scan … tú puedas hacer todo el tema de exploración. Y si vas a limpiar, ahí sí que te diga
  que deberías hacer un scan nuevamente … siempre guardar como el dato completo del último scan. Ya el historial
  … sería más un resumen, un extracto de cada uno.»
- 13:39 — por qué no sugiere ahorrar espacio en la nube; un modo opcional, bajo decisión del usuario, para
  limpiar archivos bloqueados por defecto que no sean del sistema.
- 13:48 — revisar MVP y pendiente; «si eso incluye muchas más cosas, … subimos una 0.3».
- 14:14 — «Mételo todo en la próxima versión … paralelizar las tareas … desde la PC y hacer todo según como lo
  tenemos definido con el SDD.» Firma de pago: «será lo único que quedará aparte pendiente».

## Estado actual del código

- **Resultado en memoria**: un solo `Tree` compacto (`crates/scanner/src/tree.rs`: `nodes`, `names`,
  `linked`, `group_len`). C: ronda 7 M de entradas y el pico del escaneo es 817 MiB (verificación del MVP).
  REQ-080 descarta el resultado anterior al analizar otro disco.
- **Mapa de carpetas de la 0.2.1**: `src/features/explorer/folder-map.ts`, en `localStorage`, recortado a 8
  niveles y 5000 carpetas, sin nombres de archivo. Es un parche: lo sustituye el escaneo guardado (REQ-081).
- **Nube**: los marcadores se detectan por atributos y cuentan 0 bytes locales (`crates/scanner/src/cloud.rs`,
  `sizing.rs`). No hay regla de nube. OneDrive, Google Drive, `DriveFS` y las raíces de `SyncRootManager` son
  protegidas (`crates/rules/src/protected.rs`), y el limpiador salta todo archivo de nube
  (`crates/cleaner/src/revalidate.rs`, `decide.rs`). G: de Google Drive no es NTFS y sale como no compatible
  (`src-tauri/src/ipc/read.rs`).
- **Protección**: lista compilada única (`PROTECTED_RULES`), sin niveles. REQ-018 (sin acciones), REQ-022
  (peligroso informativo), REQ-030 (no editable) y D1. El motor actúa por id de regla, nunca por ruta.
- **Reglas con admin**: 16 en el seed: `docker-vhdx`, `wsl-distro-vhdx`, `windows-temp`,
  `windows-update-cache`, `delivery-optimization`, `wer-reports`, `kernel-dumps`, `windows-logs`, `prefetch`,
  `nvidia-app-ota`, `game-pso-libs`, `package-cache`, `pagefile`, `hiberfil`, `winsxs`, `windows-old`.

## Decisiones técnicas propuestas

- **Formato del escaneo guardado**: serialización propia del `Tree` (cabecera con versión, serial del volumen,
  fecha, contadores; secciones de nodos, nombres y enlaces), comprimida por bloques con la Compression API de
  Windows (`XPRESS_HUFF`, sin crate nuevo) y con SHA-256 de CNG al final. Escritura atómica (`.tmp` +
  `MoveFileExW` con `REPLACE_EXISTING | WRITE_THROUGH`). Estimación para C: 250–400 MB sin comprimir, 80–150 MB
  comprimido; se mide en la PC (T-PC1) antes de cerrar el formato.
- **Explorar el guardado**: el backend carga el fichero en el mismo hueco de memoria que un escaneo vivo
  (un solo árbol a la vez, REQ-041) y responde `get_node`, desglose y recomendaciones estimadas con el mismo
  código. Las acciones piden un `scan_id` vivo; uno cargado de disco es de solo lectura.
- **Crecimiento**: al terminar cada escaneo se guarda en el historial un extracto (fecha, usado, categorías y
  los tamaños de las carpetas hasta profundidad 3). Crecimiento = diferencia con el extracto anterior del mismo
  volumen; no hace falta conservar dos árboles completos.
- **Deshidratar OneDrive**: quitar `FILE_ATTRIBUTE_PINNED` y poner `FILE_ATTRIBUTE_UNPINNED` con
  `SetFileAttributesW` (lo mismo que «Liberar espacio» del Explorador y `attrib -P +U`). El motor de
  sincronización deshidrata; la app nunca borra ni abre los datos. Solo para archivos en una raíz de
  `SyncRootManager` cuyo proveedor admite deshidratación y que están sincronizados
  (`CfGetPlaceholderStateFromAttributeTag` → `CF_PLACEHOLDER_STATE_IN_SYNC`).
- **Google Drive para escritorio**: en modo «stream» vive en una unidad virtual no NTFS y su caché en
  `%LOCALAPPDATA%\Google\DriveFS\<cuenta>\content_cache`. Solo se mide y se da la guía oficial (Preferencias →
  límite de caché / desconectar cuenta). En modo «mirror» los archivos son locales normales dentro de una ruta
  protegida: se informa del tamaño y se sugiere pasar a «stream».
- **Modo experto**: dos niveles en la lista protegida. «Sistema» (siempre bloqueado) y «datos del usuario»
  (carpetas personales, Descargas, `steamapps\common`, `.git`), desbloqueables solo con el modo experto.
  Acciones manuales sobre nodos del escaneo vivo, solo a la Papelera, cada orden confirmada con TaskDialog
  nativo que lista rutas y tamaños; revalidación de REQ-031 por elemento.
- **Ayudante elevado**: `spacewise-helper.exe` separado, lanzado con `ShellExecuteExW` (`runas`) solo cuando el
  usuario pide una acción con admin. Habla por una tubería con nombre aleatorio cuya ACL solo deja al SID del
  usuario, comprueba el PID y la ruta de imagen del cliente, acepta un conjunto cerrado de órdenes con ids de
  regla (nunca rutas) y termina al acabar o tras 60 s sin órdenes.
- **MFT/USN**: con el ayudante, `FSCTL_ENUM_USN_DATA` enumera la MFT entera (registros con `FileReferenceNumber`,
  padre y nombre) y los tamaños se completan por directorio; con un escaneo guardado y el diario USN intacto
  (mismo `UsnJournalID`), `FSCTL_READ_USN_JOURNAL` aplica solo los cambios. Si el diario se reinició o se
  desbordó, escaneo completo.
- **Duplicados**: candidatos por tamaño ≥ 1 MiB desde el árbol; luego hash de los primeros 64 KiB y, si
  coincide, SHA-256 completo con CNG. Se saltan nube, protegidas del nivel sistema, enlaces duros con el mismo
  `FileId` y reparse points. Siempre queda al menos una copia.
- **Red**: las unidades de red no tienen Papelera; se escanean y se ven, nunca se limpian (lista «Nunca»: no
  hay borrado definitivo fuera de REQ-050).
- **Portable**: tareas programadas con la ruta del `.exe` portable si está en un disco fijo; actualización
  descargando el zip de la release, verificado con la misma clave del updater, y cambio de los `.exe` en el
  siguiente arranque.

## Riesgos

- Ficheros grandes en disco por el escaneo guardado: se informa del tamaño en Ajustes y se borra con «Borrar
  datos locales».
- Los nombres de archivo quedan en disco: cambia la política de privacidad (antes solo nombres de carpetas).
- El ayudante elevado es la superficie de ataque nueva más seria: se trata en el modelo de amenazas (F9).
- El modo experto contradice D1; requiere el cambio explícito de REQ-018, REQ-022, REQ-030 y D1.

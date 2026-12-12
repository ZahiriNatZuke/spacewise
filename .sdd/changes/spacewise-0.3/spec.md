# Specification: Spacewise 0.3.0: último escaneo completo, nube, modo experto, fase 2 y fase 3

## Summary

La 0.3.0 cambia el producto en cinco frentes: (1) cada disco conserva en disco su último escaneo completo, que
se ve y se explora al abrir la app, y limpiar exige analizar de nuevo; (2) la nube aparece como oportunidad de
ahorro sin borrar nada (deshidratar OneDrive, guía para Google Drive); (3) un modo experto opcional deja limpiar,
solo a la Papelera, los datos del usuario que hoy están protegidos, nunca el sistema; (4) la fase 2 del MVP:
ayudante elevado bajo demanda, MFT/USN y las 16 reglas con admin; (5) la fase 3: duplicados, crecimiento entre
escaneos, exclusiones, USB, red y la versión portable con tareas y actualización. La firma de pago queda fuera.

Los requisitos del MVP (`.sdd/changes/spacewise-mvp/spec.md`, REQ-001 a REQ-080) siguen vigentes salvo los que
la sección «Cambios a requisitos del MVP» reescribe. Los nuevos empiezan en REQ-081.

## Requirements

### Correcciones de la 0.2.1 (ya en `main`, 7b662ba)

- **REQ-081** — Las notas de una actualización se ven con formato (títulos, listas, negrita) en la app y como
  texto plano sin secuencias escapadas en el diálogo nativo; al confirmar la actualización solo hay un diálogo
  visible; el Resumen titula siempre «Último escaneo» y, si se descartó, lo dice debajo; el botón «Volver a
  analizar» no parte su texto; el desglose cuenta `AppData` como Aplicaciones y las cachés de herramientas de
  desarrollo (`.npm`, `.vscode`, conda…) como Desarrollo.
  - Request: "Ahí tienes unos fallos a corregir en el proyecto de spacewise … sacamos un fix con los ajustes" (2026-12-12 13:13, con capturas)
  - Verify: tests de `release-notes`, `UpdateDialog`, `native_confirm::tests`, `SummaryScreen` y `categorize` en CI verde de 7b662ba + manual en la PC con una actualización real (T-PC6)

### Último escaneo completo por disco

- **REQ-082** — Tras avisar que un escaneo terminó, el motor guarda en segundo plano el árbol completo de esa
  unidad (todas las carpetas y archivos con nombre, tamaños lógico y en disco, atributos de nube, categoría,
  `FileId` y fecha) en `<datos>\scans\<serial-del-volumen>.sws`, sustituyendo atómicamente el anterior de esa
  misma unidad. El fichero lleva cabecera con versión de formato, serial y letra del volumen, `UsnJournalID` y
  USN final si se conocen, fecha, contadores, va comprimido con la Compression API de Windows y termina con un
  SHA-256 de todo lo anterior.
  Un escaneo cancelado o fallido no toca el fichero guardado. El resultado se explora y se limpia sin esperar
  al guardado; los guardados van de uno en uno y uno más viejo nunca pisa el de un escaneo más reciente de la
  misma unidad. Cuando acaba, el motor avisa (`scan://saved`, con el error si no se pudo guardar) y la
  interfaz pone al día la lista de escaneos guardados y el historial.
  - Request: "siempre guardar como el dato completo del último scan" (2026-12-12 13:34)
  - Verify: test de ida y vuelta (árbol sintético → fichero → árbol igual nodo a nodo); test de escritura atómica (fallo simulado a mitad deja el anterior intacto); test de escaneo cancelado; test de que el fin del escaneo llega antes del guardado y de que un guardado viejo no pisa uno nuevo (`the_scan_is_finished_before_it_is_saved_and_saves_never_go_back_in_time`); manual en la PC con C: midiendo tamaño del fichero y tiempo de guardado (T-PC1)

- **REQ-083** — Al arrancar, cada disco con escaneo guardado muestra en el Resumen su desglose por categorías,
  su fecha y el botón «Explorar». Explorar carga el fichero guardado en el mismo hueco de memoria que un escaneo
  vivo (un solo árbol cargado a la vez, REQ-041) y permite navegar a cualquier profundidad, ver los tamaños y
  abrir una carpeta en el Explorador si todavía existe. Las recomendaciones se calculan sobre el árbol guardado
  y se marcan «estimadas a partir del análisis del <fecha>».
  - Request: "cuando tú lo abras tengas … la visualización del último scan que se le hizo a cada uno de los discos, y sobre ese scan … tú puedas hacer todo el tema de exploración" (2026-12-12 13:34)
  - Verify: test del estado del motor (cargar guardado de C: con un escaneo vivo de D: descarta el árbol de D: de memoria sin tocar su fichero); test de componente: Resumen con escaneos guardados de dos discos; test de navegación a más de 8 niveles sobre un guardado; manual en la PC tras reiniciar la app (T-PC1)

- **REQ-084** — Sobre un escaneo cargado de disco no hay acciones de limpieza: la vista previa, la limpieza y el
  modo experto muestran «Estos datos son del <fecha> y pueden haber cambiado. Vuelve a analizar para limpiar», con
  el botón «Analizar ahora». El backend rechaza con `Rejected` cualquier orden de limpieza cuyo `scan_id` no sea
  el del escaneo vivo de esta sesión.
  - Request: "Y si vas a limpiar, ahí sí que te diga que deberías hacer un scan nuevamente, porque los datos pueden variar" (2026-12-12 13:34)
  - Verify: test de IPC: `preview_cleanup`, `clean` y las órdenes del modo experto con el `scan_id` de un guardado devuelven `Rejected`; test de componente del aviso y del botón

- **REQ-085** — El fichero guardado se valida al cargar (versión, tamaño máximo declarado y real, SHA-256,
  índices de nodos y nombres dentro de rango, árbol sin ciclos); si algo falla se descarta, se registra en el log
  de diagnóstico y el disco aparece como «sin escaneo guardado». No guarda contenido de archivos. Ajustes muestra
  cuánto ocupan los escaneos guardados y permite borrarlos; «Borrar datos locales» también los borra. El mapa de
  carpetas de la 0.2.1 en `localStorage` se borra al arrancar la 0.3.0. La política de privacidad dice que los
  nombres de carpetas y archivos del último escaneo se guardan en el equipo y nunca salen de él.
  - Request: derived: REQ-048/REQ-049 (privacidad) y REQ-063 (entrada no confiable) aplicadas al fichero nuevo
  - Verify: fuzz/tests de validación con ficheros truncados, con hash alterado, con índices fuera de rango y con un ciclo; test de borrado desde Ajustes; test de migración que borra `spacewise.folderMap.*`; revisión de `docs/privacy.*.md`

### Historial y crecimiento

- **REQ-086** — Cada escaneo terminado añade al historial de su volumen un extracto (en segundo plano, junto al
  guardado de REQ-082): fecha, capacidad, usado, bytes por categoría y el tamaño de cada carpeta hasta
  profundidad 3. Se guardan los 30 extractos más recientes por volumen. El Historial muestra la evolución del
  usado y, para el último escaneo, las carpetas que más crecieron y menguaron respecto al extracto anterior.
  - Request: "Ya el historial … sería más un resumen, un extracto de cada uno" (2026-12-12 13:34); non-goal del MVP «historial y crecimiento entre escaneos»
  - Verify: test del cálculo de diferencias entre dos extractos sintéticos; test de rotación a 30; test de componente del Historial

### Nube

- **REQ-087** — El Resumen y el Explorador muestran, para cada raíz de sincronización registrada (OneDrive,
  Google Drive en modo espejo y cualquier proveedor de `SyncRootManager`), cuánto ocupa en el disco y cuánto está
  solo en la nube. La unidad virtual de Google Drive para escritorio se lista como «Nube (Google Drive)», sin
  botón de escanear, y la caché de `DriveFS` se mide y se muestra con la guía oficial para reducirla.
  - Request: "por qué no sugiere ahorrar espacio en la nube" (2026-12-12 13:39)
  - Verify: test del agregador con raíces simuladas; manual en la PC con OneDrive y Google Drive reales (T-PC4)

- **REQ-088** — Para archivos de una raíz de sincronización cuyo proveedor admite deshidratación, que están
  sincronizados (`CF_PLACEHOLDER_STATE_IN_SYNC`), hidratados y sin «Mantener siempre en este dispositivo», la app
  ofrece «Liberar espacio (queda en la nube)»: quita `PINNED` y pone `UNPINNED` con `SetFileAttributesW`, sin
  abrir, leer ni borrar el archivo. La recomendación agrupa por carpeta y ordena por tamaño; la orden pasa por la
  vista previa y la confirmación nativa, se registra en el log de operaciones y, al terminar, se mide el espacio
  liberado de verdad. Esta acción no es borrar y no rompe REQ-033.
  - Request: "por qué no sugiere ahorrar espacio en la nube" (2026-12-12 13:39); non-goal del MVP «deshidratar archivos de OneDrive»
  - Verify: test del filtro de candidatos con estados simulados (pinned, no sincronizado, ya deshidratado quedan fuera); test de que la acción solo llama a `SetFileAttributesW` y nunca a `DeleteFile`/`IFileOperation`; manual en la PC: un archivo de 100 MB de OneDrive pasa a «solo en línea» y sigue en la web (T-PC4)

### Modo experto

- **REQ-089** — La lista protegida compilada se divide en dos niveles. **Sistema** (siempre bloqueado): Windows,
  archivos de programa, `ProgramData` protegido, arranque y recuperación, Papelera y `System Volume Information`,
  ficheros de paginación e hibernación, credenciales y claves (`.ssh`, `.gnupg`, `.aws`, `.kube`, `secrets`,
  `.env*`, `Credentials`, `Protect`, `Crypto`), sesiones de navegadores y mensajería, estado de apps de la
  Store y raíces de nube. **Datos del usuario** (bloqueado por defecto): Documentos, Escritorio, Imágenes,
  Vídeos, Música, Descargas (en el perfil y en la raíz de cualquier disco), `steamapps\common` y `.git`. El nivel
  de cada entrada está compilado; nada en tiempo de ejecución lo cambia.
  - Request: "un modo opcional, bajo decisión del usuario, para limpiar archivos bloqueados por defecto que no sean del sistema" (2026-12-12 13:39)
  - Verify: test que recorre `PROTECTED_RULES` y comprueba el nivel de cada entrada contra la tabla de la spec; review de que no hay ajuste que mueva una entrada de nivel

- **REQ-090** — El modo experto está apagado por defecto. Se enciende en Ajustes tras un TaskDialog nativo que
  explica qué desbloquea y qué no; mientras está encendido, una franja fija lo dice en todas las pantallas y deja
  apagarlo con un clic. Se apaga solo al cerrar la app.
  - Request: "bajo decisión del usuario" (2026-12-12 13:39); derived: decisión de diseño de esta spec, pregunta abierta Q1
  - Verify: test de ajustes (arranca apagado aunque se cerró encendido); test de componente de la franja; test de que encender exige la confirmación nativa del backend

- **REQ-091** — Con el modo experto encendido y un escaneo vivo, el Explorador ofrece «Enviar a la Papelera» sobre
  carpetas y archivos que no están en el nivel Sistema ni contienen nada de él. El IPC manda ids de nodo, nunca
  rutas; el backend resuelve cada ruta desde el árbol vivo, muestra un TaskDialog nativo con la lista de rutas y
  el total (como mucho 50 elementos por orden), y por cada elemento aplica la revalidación de REQ-031 (identidad
  `FileId`, reparse points, volumen fijo) y la comprobación contra el nivel Sistema. Va siempre a la Papelera,
  nunca borrado definitivo; los archivos de nube nunca se tocan (REQ-033). Todo queda en el log de operaciones
  con la marca «modo experto». El resultado cuenta como enviado solo lo que fue a la Papelera: lo que se quedó
  dentro de una carpeta (excluido en Ajustes, protegido, de nube o que la Papelera no aceptó) se mide con los
  tamaños del análisis y se dice aparte.
  - Request: "limpiar archivos bloqueados por defecto que no sean del sistema" (2026-12-12 13:39)
  - Verify: tests del motor en sandbox: un nodo de Descargas va a la Papelera con el modo encendido y se rechaza apagado; un nodo cuyo descendiente es `.ssh` se rechaza; un junction sustituido entre escaneo y orden se rechaza; más de 50 ids se rechaza; test de que el IPC no acepta rutas

### Fase 2: ayudante elevado

- **REQ-092** — `spacewise-helper.exe` es un binario aparte que se lanza solo cuando el usuario pide una acción
  que necesita admin, con `ShellExecuteExW` y el verbo `runas` (UAC visible). Se comunica por una tubería con
  nombre aleatorio creada por la app con una ACL que solo deja al SID del usuario actual, comprueba que el
  cliente es el proceso que lo lanzó (PID y ruta de imagen en la carpeta de instalación), acepta un conjunto
  cerrado de órdenes tipadas (`RunRule{rule_id}`, `ScanMft{volume}`, `ReadUsn{volume, from}`, `Quit`) y nunca una
  ruta, comando o argumento libre. Termina al acabar la orden o tras 60 s sin órdenes. No hay servicio, tarea ni
  inicio automático con admin.
  - Request: non-goal del MVP, fase 2: «ayudante elevado separado»; "Mételo todo en la próxima versión" (2026-12-12 14:14)
  - Verify: tests del protocolo (orden desconocida, campos de más, `rule_id` que no es admin → rechazo); test de ACL de la tubería; manual en la PC: UAC aparece, otro usuario no puede abrir la tubería, el ayudante sale solo (T-PC2)

- **REQ-093** — Las 16 reglas con `requires_admin` del seed pasan a ser accionables a través del ayudante, con
  las mismas reglas de riesgo que REQ-022: `seguro` y `revisar` se ejecutan; `peligroso` sigue informativo
  (`pagefile`, `hiberfil`, `winsxs` se hacen solo con la herramienta oficial que la regla nombra, `DISM` o
  `powercfg`, y siempre tras confirmación nativa). El ayudante vuelve a aplicar la lista protegida del nivel
  Sistema salvo la excepción de cada regla y la revalidación de REQ-031.
  - Request: non-goal del MVP, fase 2: «ejecutar las 16 reglas con `requires_admin`»
  - Verify: test por regla en sandbox del ayudante sin elevar (modo test); manual en la PC de `windows-temp`, `windows-update-cache` y `delivery-optimization` (T-PC2)

- **REQ-094** — Con el ayudante disponible, el escaneo de una unidad NTFS puede usar la MFT
  en vez de recorrer directorios, con el mismo árbol de salida y los mismos tamaños. Se lee el `$MFT` en bruto, en
  bloques grandes (cambiado el 2026-12-12 por petición del usuario: `FSCTL_ENUM_USN_DATA` no da tamaños y listar cada
  carpeta era más lento que el escaneo normal), y tiene que ser más rápido que el escaneo normal. Si la unidad no se
  puede leer así, escaneo normal. Con un escaneo guardado de ese volumen cuyo `UsnJournalID`
  coincide y cuyo USN final sigue en el diario, «Volver a analizar» aplica solo los cambios del diario
  (`FSCTL_READ_USN_JOURNAL`); si no coincide o el diario se desbordó, escaneo completo. El modo sin admin del MVP
  sigue siendo el de por defecto.
  - Request: non-goal del MVP, fase 2: «escaneo por MFT y rescaneo incremental por USN»
  - Verify: test de aplicación de registros USN sintéticos sobre un árbol; manual en la PC: escaneo MFT y escaneo normal de D: dan el mismo total (±0,1 %) y el rescaneo USN tras crear y borrar archivos los refleja (T-PC3)

### Fase 3

- **REQ-095** — El Explorador ofrece «Buscar duplicados» sobre el escaneo vivo: candidatos por tamaño igual
  (mínimo 1 MiB, ajustable de 64 KiB a 1 GiB), luego SHA-256 de los primeros 64 KiB y, si coincide, del archivo
  entero con CNG. Quedan fuera los archivos de nube, los del nivel Sistema, los enlaces duros con el mismo
  `FileId` y los reparse points. Cada grupo muestra rutas, fechas y espacio recuperable.
  - Request: non-goal del MVP, fase 3: «duplicados por hash»
  - Verify: test con árbol sintético (iguales, mismo tamaño distinto contenido, enlaces duros, nube); test de cancelación a mitad

- **REQ-096** — Desde un grupo de duplicados el usuario elige qué copias enviar a la Papelera; la app impide
  quitar todas y deja siempre al menos una. Antes de mover cada copia comprueba que su `FileId`, tamaño y fecha
  siguen iguales y que la copia que se queda existe; si no, la salta y lo registra. Las copias del nivel Datos del
  usuario solo se pueden quitar con el modo experto.
  - Request: non-goal del MVP, fase 3: «duplicados por hash»
  - Verify: tests del motor en sandbox: intentar quitar todas las copias se rechaza; una copia cambiada entre análisis y orden se salta; una copia en Descargas sin modo experto se rechaza

- **REQ-097** — Ajustes permite añadir hasta 100 exclusiones con patrones (`*`, `?`, `**`, variables de entorno
  conocidas), validadas al guardarlas. Lo excluido se sigue midiendo pero nunca es candidato de ninguna regla, de
  duplicados ni del modo experto, y se ve en el Explorador con su marca. Las exclusiones no pueden reducir la lista
  protegida.
  - Request: non-goal del MVP, fase 3: «exclusiones con patrones definidas por el usuario»
  - Verify: tests del matcher (incluye `**` y mayúsculas/minúsculas de NTFS); test de que una ruta excluida no aparece en vista previa; test de que un patrón no puede «desproteger»; test de que una exclusión guardada después del análisis (o mientras corre) recalcula sin reescanear las estimaciones de las recomendaciones y de la vista previa igual que un análisis nuevo con ella, que quitarla las devuelve, y que una vista previa anterior ya no se ejecuta

- **REQ-098** — En unidades extraíbles o USB con NTFS las reglas `seguro` y `revisar` sin admin son accionables
  con una confirmación nativa extra que nombra la unidad; la revalidación exige que el serial y la letra del
  volumen sigan siendo los de la vista previa. Si la unidad no tiene Papelera activa, esas reglas vuelven a ser
  informativas. En unidades FAT32/exFAT sigue sin poder escanearse.
  - Request: non-goal del MVP, fase 3: «limpieza en unidades extraíbles o USB»
  - Verify: test de revalidación con serial cambiado; manual en la PC con un USB NTFS (T-PC5)

- **REQ-099** — Las unidades de red asignadas se pueden escanear (recorrido por directorios, sin MFT) y ver en el
  Resumen y el Explorador. Nunca se limpian: no tienen Papelera y Spacewise no borra de forma definitiva fuera de
  REQ-050. Sus candidatos son informativos con ese motivo.
  - Request: non-goal del MVP, fase 3: «unidades de red»
  - Verify: test del clasificador de volúmenes (red → sin acciones); manual en la PC con un recurso SMB (T-PC5)

- **REQ-100** — La versión portable puede crear tareas programadas (REQ-066 a REQ-072) que apuntan al
  `spacewise-cli.exe` portable, solo si está en una unidad fija; si el `.exe` se mueve, la tarea lo detecta al
  ejecutarse, no hace nada y la app lo avisa al abrirse.
  - Request: non-goal del MVP, fase 3: «tareas programadas … en la versión portable»
  - Verify: test del scheduler con ruta en unidad extraíble → rechazo; manual en la PC (T-PC6)

- **REQ-101** — La versión portable puede actualizarse sola: al confirmar, descarga el zip de la release de
  GitHub, lo verifica con la clave pública del updater ya incrustada (la firma `.sig` de la release), lo deja en
  `<portable>\update\` y en el siguiente arranque sustituye los `.exe` y borra la carpeta. Si la verificación
  falla, no se toca nada. Sigue preguntando antes de instalar (D4).
  - Request: non-goal del MVP, fase 3: «autoactualización en la versión portable»
  - Verify: test de verificación con firma válida, alterada y de otra clave; test del cambio en el arranque con un fallo simulado (deja los `.exe` viejos); manual en la PC (T-PC6)

### Revisión de UI del 2026-12-12

- **REQ-102** — En el Resumen, cuando al desplazarse la barra por categorías sale de la vista por arriba, una
  copia fina de solo la barra segmentada (sin «X usado de Y», sin escala ni leyenda) queda fijada arriba del área
  de desplazamiento, con el ancho de la columna de contenido, y aparece y desaparece con una transición suave
  (solo opacidad con «Reducir animaciones»). Señalar una categoría funciona en ella igual que en la barra
  completa: al pasar el puntero por un segmento se atenúa el resto en las dos barras y en la tabla, y al pasar por
  una fila se señala su categoría en las dos. La copia es solo visual (`aria-hidden`); la semántica sigue en la
  barra de verdad. Usa los tokens de color existentes en tema claro y oscuro.
  - Request: "Cuando haces scroll en la tabla … tiene el hover ese de que, cuando seleccionas un elemento, te selecciona todos los elementos de esa categoría y te selecciona en la parte de arriba, en la barra general, la categoría … Si esa barra se te quedara arriba, joya … solamente la barra. La parte de abajo que dice «tanto usado de tanto», no. Ni la parte de aplicaciones y sistema, no." y "cuando haces scroll, la barra se quede sticky y cambie el ancho … la puedes poner más finita, pero para que tengas una idea visual de dónde estás seleccionando." (revisión de un amigo que el usuario transmitió el 2026-12-12)
  - Verify: tests de componente (`table-order.test.tsx`): con IntersectionObserver simulado la copia aparece solo cuando la barra sale por arriba, no lleva cifras, leyenda ni botones, y refleja el señalado desde la copia y desde fuera + manual en la PC desplazando una lista larga, en tema claro y oscuro y con «Reducir animaciones»

- **REQ-103** — Las recomendaciones del Resumen se ordenan por defecto por categoría, en el orden de los
  segmentos de la barra (el mismo `SEGMENT_ORDER` que la pinta), y dentro de cada categoría de mayor a menor
  espacio recuperable. Sustituye al orden solo por espacio de REQ-015. La pestaña Limpieza, que no tiene barra,
  conserva su orden.
  - Request: "ya que esto aquí abajo es una tabla y está ordenada por espacio … sería ordenarlo por la barra de arriba. Por defecto … que primero esté todo lo que está ocupado en aplicaciones, después todo lo que está ocupado en sistema, después todo lo que está ocupado en «Otro», y por último todo lo que está ocupado en «Sistema y no contabilizado»." (revisión de un amigo que el usuario transmitió el 2026-12-12)
  - Verify: tests de componente del orden por defecto y de `byBarOrder` (una fila sin categoría cuenta como «Otros») + manual en la PC

- **REQ-104** — En la tabla de recomendaciones del Resumen, las cabeceras «Se libera», «Riesgo» y «Se regenera»
  son botones que ordenan: «Se libera» de mayor a menor y, con otro clic, de menor a mayor; «Riesgo» primero lo de
  más riesgo (protegido, peligroso, revisar, seguro) y, con otro clic, primero lo seguro; «Se regenera» primero
  los que sí y, con otro clic, primero los que no. Un tercer clic o un clic en «Qué es» vuelve al orden de REQ-103.
  La cabecera activa lleva `aria-sort` y una flecha pequeña; se manejan con el teclado. El orden es solo de la
  vista, estable (dentro de un grupo sigue el orden de REQ-103) y no se guarda; la selección, el detalle abierto y
  el señalado de la barra se conservan al reordenar.
  - Request: "dar la opción … títulos en la tabla … «Qué es», «Se libera», «Riesgo», «Se regenera» … que tú le des en «Se libera» … y entonces te lo ponga por espacio, de mayor a menor o de menor a mayor. Por riesgo, todos los que están en riesgo para un lado, los que están sin riesgo para otro. «Se regenera», los que están en sí para un lado y los que están en no para otro." (revisión de un amigo que el usuario transmitió el 2026-12-12)
  - Verify: tests de componente de cada cabecera y su segundo y tercer clic, `aria-sort`, teclado, orden estable y selección, detalle y señalado conservados + manual en la PC

### Corrección de la prueba en la PC del 2026-12-12

- **REQ-105** — La limpieza programada actúa solo sobre lo que el usuario aprobó en la app:
  - Ámbito: el CLI resuelve los marcadores de carpeta (`{Projects}` y el resto) con las carpetas elegidas en
    Ajustes, leídas del mismo `settings.json` y con la misma función que la app (`MarkerSettings`), y aplica las
    mismas exclusiones (REQ-097). Solo si Ajustes no elige carpeta se usa la detectada, igual que en la app.
  - Conjunto aprobado: al guardar una tarea en modo «limpiar», la UI pide una vista previa del análisis de esta
    sesión y manda solo su id de plan; el backend guarda como conjunto aprobado sus elementos de las reglas de la
    tarea (regla + ruta + tamaño, hasta 20 000) en `scheduled\approved\<tarea>.<aprobación>.json`, y la tarea
    guarda el id, la cantidad y el total. Sin análisis o sin elementos que aprobar, la tarea no se guarda.
  - En cada ejecución solo se limpia lo que está dentro del conjunto aprobado; lo demás se salta, se registra en
    el oplog, se avisa con un toast y cuenta como saltado. Si el archivo del conjunto falta o no coincide con la
    tarea, la ejecución falla sin tocar nada.
  - Freno de lo aprobado: si lo que va a mover supera lo aprobado en más de max(10 %, 256 MiB), no mueve nada,
    se informa con «frenada: …» por regla y no se registra en el historial de la tarea. Se mantiene el freno
    relativo por regla de REQ-068.
  - Tareas de versiones anteriores: una tarea «limpiar» sin conjunto aprobado no limpia nada (sale como saltada,
    con el motivo «guárdala de nuevo») hasta que se edita y se guarda tras analizar; la app la marca con un aviso.
    Las tareas «solo analizar» siguen igual.
  - Request: «la limpieza programada ignora la carpeta de proyectos elegida en Ajustes … ese freno solo salta con diferencias de más de 1 GB» (informe del coordinador de la prueba en la PC del 2026-12-12: la app proponía 60 MB de una caché de Angular de prueba y la tarea iba a mover 21,3 GB de los proyectos reales; la paró el freno de 1 GB)
  - Verify: tests de Rust `a_scheduled_run_uses_the_projects_folder_chosen_in_settings`,
    `a_scheduled_run_never_cleans_what_was_not_approved`,
    `a_clean_task_of_an_earlier_version_cleans_nothing_until_saved_again`,
    `an_approved_set_that_does_not_match_the_task_is_refused` y `a_run_over_the_approved_estimate_moves_nothing`
    (`crates/cli`), `the_approval_limit_is_ten_percent_or_256_mib`,
    `a_run_over_the_approved_estimate_is_stopped_as_a_whole` y
    `only_the_approved_items_survive_and_the_rest_is_reported` (`unattended.rs`),
    `approved_sets_round_trip_must_match_the_task_and_are_pruned` (`scheduled_store.rs`),
    `a_configured_projects_folder_wins_over_the_detected_one` (`crates/rules`),
    `a_clean_task_stores_the_approved_preview_and_refuses_without_one` (`src-tauri`); vitest
    `schedule.test.tsx`, `mock.test.ts` y contrato; manual en la PC (T-PC7)

## Cambios a requisitos del MVP

- **REQ-018** (reescrito) — Las zonas protegidas se escanean y se miden como el resto y se ven con su tamaño y un
  candado. Las del nivel Sistema (REQ-089) no ofrecen ninguna acción. Las del nivel Datos del usuario no ofrecen
  acciones salvo con el modo experto encendido (REQ-090, REQ-091), y entonces solo «Enviar a la Papelera».
- **REQ-022** (ampliado) — Además de lo del MVP: las reglas con `requires_admin` son accionables a través del
  ayudante (REQ-093); en unidades extraíbles con NTFS, según REQ-098; en unidades de red, nunca (REQ-099).
- **REQ-030** (reescrito) — La lista protegida está compilada con el nivel de cada entrada (REQ-089), no es
  editable desde la app y nada del nivel Sistema se borra aunque una regla lo cubra (salvo las excepciones
  compiladas de cada regla). Las exclusiones del usuario (REQ-097) solo añaden protección.
- **REQ-033** (ampliado) — La deshidratación de REQ-088 no abre, lee ni borra archivos de nube y no cuenta como
  limpieza de la carpeta de nube.
- **REQ-080** (reescrito) — En memoria hay un solo árbol cargado (escaneo vivo o guardado). Cada unidad conserva
  en disco su último escaneo completo (REQ-082), así que analizar otra unidad ya no hace que se pierda: el
  Resumen de la anterior dice «Último escaneo del <fecha>» y su botón «Explorar» lo carga. El aviso «Se descartó
  al analizar X:» desaparece.
- **REQ-079** (ampliado) — La portable gana tareas programadas y actualización según REQ-100 y REQ-101.
- **REQ-068** (ampliado) — Además del freno relativo por regla, una tarea «limpiar» solo actúa sobre el
  conjunto aprobado al guardarla y con el freno de lo aprobado de REQ-105.
- **REQ-015** (ampliado) — La lista de recomendaciones del Resumen se ordena por defecto como dice REQ-103 y se
  puede reordenar por columnas según REQ-104.
- **D1** (reescrito) — Zonas protegidas en dos niveles: Sistema nunca ofrece acciones; Datos del usuario solo con
  el modo experto y solo a la Papelera.

## Acceptance scenarios

### Scenario: abrir la app al día siguiente
Given C: y D: se escanearon ayer
When se abre la app
Then el Resumen de C: y D: muestra su desglose y la fecha, «Explorar» de C: navega a cualquier carpeta, y
«Limpiar» pide volver a analizar.

### Scenario: liberar espacio de OneDrive
Given 20 GB de OneDrive están descargados y sincronizados
When el usuario acepta «Liberar espacio (queda en la nube)»
Then los archivos pasan a solo en línea, el log lo registra y el espacio liberado medido se muestra; en la web
de OneDrive siguen todos.

### Scenario: modo experto en Descargas
Given el modo experto está encendido y hay un escaneo vivo de C:
When el usuario envía `Descargas\instaladores` a la Papelera
Then aparece el TaskDialog con la ruta y el tamaño, la carpeta acaba en la Papelera y el log la marca como
«modo experto». `C:\Windows` y `.ssh` siguen sin ninguna acción.

### Scenario: regla con admin
Given el usuario pide limpiar `windows-update-cache`
When acepta la UAC
Then el ayudante ejecuta solo esa regla, la app muestra el resultado y el ayudante termina.

## Edge cases and failure behavior

- Disco lleno al guardar el escaneo: se mantiene el anterior y se avisa en el Resumen.
- Escaneo guardado de un volumen reformateado (otro serial con la misma letra): no se muestra para esa letra.
- UAC rechazada: la acción queda sin hacer y la regla vuelve a su estado; no se reintenta sola.
- Ayudante que no responde en 30 s: la app cierra la tubería y lo termina.
- OneDrive en pausa: la deshidratación se aplica igual pero el espacio no baja; se dice «OneDrive liberará el
  espacio al reanudar la sincronización».
- Duplicado que desaparece entre el análisis y la orden: se salta y se registra.

## Non-functional requirements

- Rendimiento: guardar el escaneo de C: en menos de 15 s y cargarlo en menos de 10 s en la máquina de
  referencia; la exploración de un guardado cumple REQ-042 (menos de 200 ms por nodo).
- Ninguna función nueva alarga el escaneo: guardar el escaneo completo y el extracto del historial ocurren
  después de avisar que el escaneo terminó, en segundo plano (petición del usuario del 2026-12-12: "buscamos
  eficiencia, efectividad y estabilidad").
- Memoria: el pico al cargar un guardado no supera el límite de REQ-041.
- Seguridad: modelo de amenazas actualizado (F4, F8 y la frontera nueva F9 del ayudante) antes de implementar.
- Privacidad: REQ-085.

## Non-goals

- **Fuera de la 0.3.0**: firma de producción de pago (decisión del usuario del 2026-12-12); escaneo de unidades
  FAT32/exFAT/ReFS; limpieza en unidades de red; deshidratar en proveedores que no la admiten.
- **Nunca** (igual que el MVP, con un matiz): limpieza del registro; borrado de WinSxS fuera de `DISM`; borrar
  nada del nivel Sistema de la lista protegida; telemetría; triturado; desinstalador; macOS y Linux; Microsoft
  Store; reglas descargadas; borrado definitivo fuera de REQ-050; instalar actualizaciones sin preguntar;
  servicio o proceso residente con admin.

## Open questions

Resueltas por el usuario el 2026-12-12 14:36 («Apruebo así», con las cuatro propuestas):

- **Q1 — Modo experto persistente**: no; se apaga al cerrar la app (REQ-090).
- **Q2 — Nivel de `.git` y `steamapps\common`**: Datos del usuario, desbloqueables con el modo experto (REQ-089).
- **Q3 — Duplicados**: mínimo por defecto 1 MiB (REQ-095).
- **Q4 — Historial**: 30 extractos por volumen (REQ-086).

## Traceability

Cada REQ nuevo o reescrito tiene al menos una tarea en `plan.md` y una fila en `verification.md` al cerrar.

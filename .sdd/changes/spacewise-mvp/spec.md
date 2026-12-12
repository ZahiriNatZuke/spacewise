# Specification: Spacewise: analizador y limpiador de disco para Windows

## Summary

Spacewise es una app de escritorio para Windows (Tauri 2 + Rust + React/TypeScript) que, sin pedir permisos de
administrador, escanea los discos fijos (C: primero) y también los extraíbles y USB, aunque en estos no limpia nada, muestra en qué se usa el espacio con una barra
segmentada por categorías, recomendaciones y un explorador navegable, y limpia la basura conocida (las 47 reglas
semilla de `docs/rules/disk-rules-seed.json`) de forma segura: vista previa, dry-run, papelera por defecto,
rutas protegidas revalidadas al borrar, sin seguir enlaces, sin hidratar la nube, con registro local y sin
telemetría. UI y documentación en español e inglés. El instalador y las actualizaciones van firmados (la firma
de producción queda pendiente de una decisión de pago, REQ-045). Código abierto MIT en un repo público de GitHub,
con actualizaciones desde GitHub Releases como única conexión de red. El mismo motor corre también sin ventana en
`spacewise-cli`, que lanzan las tareas programadas del usuario en el Programador de tareas de Windows, sin
proceso residente ni inicio automático (REQ-066 a REQ-072). La seguridad cubre toda la app, no solo el borrado
(REQ-055 a REQ-065). Las decisiones del usuario del 2026-12-02 están en «Open questions».

El análisis y las decisiones de alcance están en `research.md`. Unidades: «GB» en base 1024, como el
Explorador de Windows.

## Requirements

### Escaneo

- **REQ-001** — Al abrir la app sin elevación, la lista de discos muestra todas las unidades montadas con letra
  de tipo `DRIVE_FIXED` o `DRIVE_REMOVABLE`, con C: primero, cada una con su capacidad y espacio libre. Cada
  unidad lleva su clase: «fija» (`DRIVE_FIXED` con un bus que no es USB según `IOCTL_STORAGE_QUERY_PROPERTY`) o
  «extraíble» (`DRIVE_REMOVABLE`, o `DRIVE_FIXED` con bus USB, como un disco USB externo). Las extraíbles se
  escanean y se visualizan igual que las fijas, pero ninguna regla de limpieza actúa sobre ellas: sus candidatos
  son solo informativos (REQ-022) y el motor rechaza limpiar en ellas (REQ-031). Las unidades de red
  (`DRIVE_REMOTE`), de CD/DVD y de RAM quedan fuera de la lista. Una unidad que no es NTFS (FAT32, exFAT) sí
  aparece, pero marcada «Formato no compatible» y sin poder escanearse (decisión del 2026-12-03). Cada unidad
  muestra siempre su barra de ocupación (capacidad y espacio libre); solo se analiza un disco a la vez y el
  desglose por categorías es solo del disco con resultado (REQ-080).
  - Request: "revisar C: principalmente y luego D:, en general todos los discos conectados"; derived: decisión del usuario del 2026-12-02 (plan-review-2, hallazgo 14): los extraíbles y USB se escanean y se visualizan, las reglas solo actúan en discos fijos y las unidades de red quedan fuera
  - Verify: test integración del enumerador de unidades contra `GetLogicalDrives`/`GetDriveTypeW` + test unitario de la clasificación con `GetDriveTypeW` y el bus simulados (`DRIVE_FIXED` SATA/NVMe → fija; `DRIVE_FIXED` USB y `DRIVE_REMOVABLE` → extraíble; `DRIVE_REMOTE`, `DRIVE_CDROM` y `DRIVE_RAMDISK` → fuera) + manual en la máquina del usuario (C: y D: visibles, C: primero; una memoria USB visible y escaneable, sin acciones de limpieza)

- **REQ-002** — El escaneo de una unidad parte de su raíz y recorre todo el árbol leyendo solo metadatos de la
  enumeración del directorio: ningún archivo regular se abre con acceso de lectura de datos durante el escaneo.
  - Request: "partiendo de la raíz"
  - Verify: review del código del crate `scanner` (sin `CreateFileW` con `GENERIC_READ`/`FILE_READ_DATA` sobre archivos) + test que escanea un árbol de prueba con un archivo bloqueado en exclusiva y termina sin error

- **REQ-003** — El escaneo no sigue ningún reparse point (junction, symlink, punto de montaje): el punto se
  muestra como entrada de tamaño casi cero con su tipo y destino, y su destino no se cuenta dentro del padre. Se
  decide por la etiqueta del reparse point: no se entra en los sustitutos de nombre
  (`IsReparseTagNameSurrogate`: junctions, symlinks, puntos de montaje) ni en los `APPEXECLINK`; los de nube
  (`IO_REPARSE_TAG_CLOUD_*`) se tratan según REQ-010 y no se entra en carpetas con `RECALL_ON_OPEN`.
  - Request: "Cuidado con directorios sensibles"; derived: decisión por etiqueta del reparse point (plan-review-1, I8)
  - Verify: test con un árbol temporal que contiene un junction y un symlink de directorio hacia otra carpeta con 100 MiB y un junction en bucle hacia su propio padre: el total no incluye esos 100 MiB y el escaneo termina

- **REQ-004** — Una carpeta sin permiso de lectura no aborta el escaneo: aparece como nodo «sin acceso» y el
  escaneo sigue con el resto.
  - Request: derived: sin admin muchas carpetas del sistema devuelven acceso denegado (research.md, «Risks and unknowns»)
  - Verify: test con una carpeta temporal cuya ACL deniega `FILE_LIST_DIRECTORY` al usuario actual

- **REQ-005** — Durante el escaneo la UI muestra resultados parciales (tamaño acumulado y nodos mayores) que se
  actualizan al menos una vez por segundo, y el usuario puede cancelarlo; tras cancelar, el proceso deja de leer
  el disco en menos de 2 s.
  - Request: derived: escaneo progresivo y cancelable pedido por usuarios de WizTree y TreeSize (research-user-feedback §1.1, §2)
  - Verify: manual escaneando C: (observar actualizaciones y cancelar) + test del motor que mide el tiempo entre la señal de cancelación y la salida de los hilos

- **REQ-006** — En un disco con penalización de búsqueda (`IncursSeekPenalty` = true) el escaneo usa un modo
  secuencial o de pocos hilos; en SSD usa paralelismo por directorio.
  - Request: derived: el paralelismo degrada los discos giratorios (research-state-of-art §3.2)
  - Verify: test unitario de la selección de estrategia con el resultado de `IOCTL_STORAGE_QUERY_PROPERTY` simulado

### Conteo

- **REQ-007** — Cada archivo y directorio tiene tamaño lógico y tamaño en disco; los totales y la barra usan el
  tamaño en disco por defecto, y el usuario puede cambiar a tamaño lógico.
  - Request: "en qué se usa exactamente cada cosa"
  - Verify: test con un archivo de 1 byte (tamaño en disco = 1 clúster salvo residente en la MFT, documentado) y un archivo de 10 MiB: ambos tamaños coinciden con `GetCompressedFileSizeW` y con «Tamaño en disco» del Explorador

- **REQ-008** — Un archivo con varios hardlinks en el mismo volumen se cuenta una sola vez en los totales (clave
  volumen + `FileId`); las demás rutas aparecen con 0 bytes atribuidos y la marca «hardlink».
  - Request: derived: el doble conteo de hardlinks es la queja principal sobre tamaños (research-user-feedback §1.2) y `uv\cache` da 154,6 GiB sumado frente a ~31 GiB reales (disk-inventory §1)
  - Verify: test con un archivo de 50 MiB y 4 hardlinks en un árbol temporal: el total del árbol suma 50 MiB, no 200 MiB

- **REQ-009** — Los archivos NTFS comprimidos y dispersos (sparse) cuentan con su tamaño real en disco, no con
  el lógico.
  - Request: derived: tamaño en disco frente a lógico (research-state-of-art §3.3)
  - Verify: test que crea un archivo sparse de 1 GiB lógico con 1 MiB escrito y uno comprimido con `FSCTL_SET_COMPRESSION` (lo mismo que hace `compact /c`, sin lanzar procesos): el tamaño en disco reportado coincide con `GetCompressedFileSizeW` (±1 clúster)

- **REQ-010** — Un archivo de nube sin copia local (atributos `RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN` u
  `OFFLINE`) se marca «solo en la nube» y cuenta 0 bytes locales; escanear y previsualizar no lo descarga.
  - Request: derived: OneDrive hidrata al abrir y WinDirStat marcó un disco al 140 % por la nube (research-state-of-art §3.6, research-user-feedback §1.2)
  - Verify: manual con OneDrive real: tras escanear la carpeta de OneDrive, un archivo «solo en línea» de más de 100 MB sigue con el icono de nube y el contador de red de OneDrive no lo descarga; más test unitario de la clasificación por atributos

- **REQ-011** — La suma de las categorías más el espacio libre de una unidad es igual a su capacidad; la
  diferencia entre lo usado según Windows y lo escaneado aparece como categoría «Sistema y no contabilizado».
  - Request: derived: la barra tiene que cuadrar con Windows como «Datos del sistema» en macOS (research.md, «Decisiones técnicas»)
  - Verify: test del agregador con datos simulados + manual: el total de la barra de C: coincide con «Usado» de Propiedades del disco (±0,1 GB)

### Árbol y poda

- **REQ-012** — Un hijo cuyo tamaño en disco es menor que `max(0,5 % del padre, 1 % de la capacidad de la unidad, 64 MiB)` no se detalla (umbral relativo al disco, decisión del 2026-12-02; configurable en `PruneConfig`): se suma a
  un nodo «otros» del padre que muestra cuántos elementos agrupa y su tamaño total, y que la vista no expande.
  - Request: "un directorio que pesa poco se descarta porque no aporta"
  - Verify: test del modelo de árbol con un directorio de 1 GiB con 200 hijos pequeños y 3 grandes: la salida tiene 3 hijos + 1 «otros» con el recuento y la suma correctos; en una unidad de 100 GiB un hijo de 500 MiB se agrupa aunque supere 64 MiB, y en una de 2 GiB manda el mínimo de 64 MiB

- **REQ-013** — La UI nunca recibe más de 40 hijos por nodo (los mayores); los restantes van al nodo «otros».
  - Request: "un directorio que pesa poco se descarta porque no aporta"
  - Verify: test del serializador hacia la UI con un nodo de 500 hijos grandes: el mensaje lleva 40 + «otros»

### Visualización

- **REQ-014** — La vista del disco con resultado (REQ-080) muestra una barra horizontal segmentada por categorías (Sistema,
  Aplicaciones, Juegos, Desarrollo, Archivos personales, Temporales y cachés, Nube, Otros, Sistema y no
  contabilizado, Libre) con leyenda, color por categoría y tamaño de cada segmento.
  - Request: "con gráficos de en qué se usa exactamente cada cosa, similar a como lo grafica macOS (referencia, no copia)"
  - Verify: manual con capturas de C: y D: en tema claro y oscuro + test de componente que comprueba un segmento y una entrada de leyenda por categoría no vacía

- **REQ-015** — Debajo de la barra hay una lista de recomendaciones ordenada por espacio recuperable, cada una con
  nombre, tamaño que se libera, nivel de riesgo, si se regenera y una explicación de qué se pierde. Ese texto
  sale de la regla (`loss_es` y `loss_en` del seed, una frase en cada idioma), no de la UI; en las reglas
  informativas dice que Spacewise no borra nada.
  - Request: "analizar y limpiar el espacio de los discos (archivos temporales y basura que se acumulan)"
  - Verify: test de componente con 5 recomendaciones simuladas (orden y campos) + manual en C:

- **REQ-016** — Una vista de exploración (sunburst o treemap) permite entrar en cualquier nodo detallado con un
  clic, volver con migas de pan y con teclado, y muestra nombre, tamaño y porcentaje del padre al pasar el
  ratón o enfocar.
  - Request: "con gráficos de en qué se usa exactamente cada cosa"
  - Verify: test end-to-end (WebDriver de Tauri o Playwright contra la UI con datos simulados): entrar tres niveles, volver por migas y por `Backspace`

- **REQ-017** — La UI cumple contraste WCAG 2.2 AA en ambos temas, sigue el tema claro/oscuro de Windows por
  defecto, se maneja entera con teclado y respeta «reducir animaciones». El usuario puede forzar el tema en
  Ajustes (Sistema, Claro u Oscuro): se aplica al momento, sin reiniciar, y se guarda en los ajustes del backend
  (campo `theme`, formato de ajustes versión 4; un fichero anterior se lee como Sistema).
  - Request: "una muy buena UI"; decisión del 2026-12-03: tema forzable desde Ajustes
  - Verify: cmd auditoría `axe-core` sin violaciones de contraste en las vistas principales + manual de navegación solo con teclado + tests de componente del selector (aplica al momento, se guarda, vuelve atrás si el backend lo rechaza, un tema guardado se aplica al abrir) + test de migración de ajustes (versión 3 → 4: `theme` = `system`)

- **REQ-018** — Las zonas protegidas (REQ-030) se escanean y se miden como el resto, se ven en las gráficas con su
  tamaño y un candado, y no ofrecen ninguna acción: ni limpieza, ni borrado, ni inclusión en una vista previa.
  - Request: "Cuidado con directorios sensibles"; decisión del usuario del 2026-12-02 (sección «Open questions», D1)
  - Verify: test de componente: un nodo con `protected: true` no muestra botones de limpieza + manual con `C:\Windows`

- **REQ-054** — La UI sigue un contrato de dirección visual propio (tipografía, paleta, movimiento y maquetas de las
  pantallas clave) aprobado por el usuario antes de implementarla, con un diseño moderno y vistoso sin los rasgos
  genéricos de «hecho por IA»: nada de degradados morados, rejillas de tarjetas con sombra, emojis como iconos,
  Inter como fuente por defecto, glassmorphism cliché ni similares. Los gráficos usan una paleta validada,
  accesible y coherente en claro y oscuro.
  - Request: "ojo con el diseño, debe ser algo moderno, vistoso, con buena ui/ux, nada de diseño quemado por la ia"
  - Verify: review con `impeccable-finish-reviewer` contra el contrato de dirección termina sin hallazgos materiales abiertos + aprobación del usuario de la dirección visual registrada en el plan

### Reglas de limpieza

- **REQ-019** — La app carga las 47 reglas de `disk-rules-seed.json`, valida cada una contra un esquema al compilar
  (en `build.rs`, que hace fallar el build del seed incrustado si alguna regla es inválida) y en el arranque, y una
  regla inválida que llegue al arranque queda desactivada con su motivo sin impedir el resto. Una regla con
  `method` = `command` es válida solo si lleva `program` (id de una herramienta de la lista permitida compilada,
  REQ-024) y `argv` (array de cadenas fijas) o bien `guide_only: true`, nunca ambos; `command` es siempre texto
  de guía y nunca se ejecuta. El esquema no admite `cwd_levels_up` ni ningún otro campo que fije el directorio de
  trabajo: los comandos corren siempre en una carpeta neutra (REQ-077).
  - Request: "replicar la limpieza hecha hace meses"; derived: el comando en texto libre no es ejecutable de forma segura (plan-review-1, B4)
  - Verify: test que carga el seed real (47 válidas: 7 con `program`/`argv` y 14 `guide_only`) y un seed con una regla rota (46 activas + 1 con error) + test de `build.rs` con un seed cuya regla `command` no tiene `program`/`argv` ni `guide_only`, y con otra que lleva `cwd_levels_up`: el build falla con el id de la regla

- **REQ-020** — Los patrones de ruta se resuelven con las variables de entorno del usuario y los marcadores
  `{Projects}` y `{SteamLibrary}`: la app los detecta sola (Steam por su clave de registro `SteamPath` o
  `libraryfolders.vdf`; los proyectos por las carpetas habituales y, si no están, por carpetas que contienen
  `.git`, `package.json`, `Cargo.toml`, `pyproject.toml` o `go.mod`, mirando solo un nivel y como mucho 60 carpetas
  por sitio). Los marcadores ya no se editan en Ajustes: una regla con un marcador sin resolver queda desactivada
  y la pantalla de Limpieza lo dice en ella, con un botón «Elegir carpeta» (diálogo nativo de carpeta abierto por
  Rust; la ruta no pasa por la interfaz, REQ-057) que guarda la ruta en los ajustes, donde un valor configurado
  manda sobre el detectado. Solo se avisa si la herramienta está instalada (Steam: clave de registro, `steam.exe`
  o `libraryfolders.vdf`; proyectos: señales de herramientas de desarrollo como `.cargo`, `.gitconfig`, `.npmrc`,
  `nodejs` o `Git`, o una carpeta de proyectos hallada); si no lo está, sus reglas no aparecen y no hay aviso. No
  existe un marcador de unidad: `{DriveD}` se eliminó (decisión del 2026-12-03, no valía para otros equipos) y un
  valor guardado para él se ignora al leer los ajustes (versión 4). Las reglas por unidad llevan el prefijo
  `{Drive}\`, que se expande a una ruta por cada unidad fija y nunca vale como raíz de una unidad. Semántica de
  los patrones: `%VAR%` es una variable de entorno; `{Nombre}` es un marcador solo si `Nombre` es uno de los dos
  de la lista cerrada, y cualquier otra llave es literal (por ejemplo `{*}` en la ruta de WSL); `*` casa cero o
  más caracteres dentro de un solo componente, nunca un separador `\`; no hay `**`, `?` ni alternativas `{a,b}`.
  La raíz fija de cada patrón (lo que queda antes del primer comodín), ya resuelta, debe ser una ruta absoluta
  local con al menos dos componentes bajo la unidad, que no sea la raíz de una unidad, ni un perfil de usuario
  (`%USERPROFILE%` o su padre), ni antecesora de una ruta protegida (REQ-030); si una variable está vacía o un
  valor (detectado o elegido) no cumple estas condiciones, la regla queda desactivada con su motivo. Los
  valores elegidos se validan igual al guardarlos.
  - Request: derived: el seed usa variables y marcadores propios (research.md, «Hechos medidos»); decisión D5 del 2026-12-02; derived: una variable vacía o un marcador `C:\` ensancharía la raíz de la regla (plan-review-1, B2); decisiones del 2026-12-03: marcadores fuera de Ajustes, aviso solo si la herramienta está instalada, `{DriveD}` eliminado
  - Verify: test unitario del resolvedor con entorno simulado, con y sin `{SteamLibrary}`, y con un valor configurado que sustituye al detectado + test con `%LOCALAPPDATA%` vacío, con `{Projects}` = `C:\` y con un valor que es antecesor de una ruta protegida: las reglas quedan desactivadas con motivo + test del matcher de `*` (no cruza `\`) y de `{*}` literal + tests por marcador de los tres casos (herramienta no instalada: sin aviso; instalada sin carpeta: aviso con el marcador; resuelta) + tests de `{Drive}` (se expande a cada unidad fija, `{Drive}`, `{Drive}\` y `{Drive}\*` nunca llegan a ser raíz de unidad, una raíz protegida sigue protegida, `{DriveD}` ya no resuelve) + test de migración de ajustes que ignora un `DriveD` guardado + tests de componente de Limpieza (aviso por marcador, «Elegir carpeta», cancelar, error)

- **REQ-021** — Cada candidato muestra el espacio que se liberaría de verdad: solo suman los archivos cuyos
  hardlinks quedan todos dentro de la selección; el resto cuenta 0 y se indica. Como la enumeración del
  directorio no trae el número de enlaces, se obtiene abriendo solo los archivos candidatos con
  `FILE_READ_ATTRIBUTES` y `FILE_FLAG_OPEN_REPARSE_POINT` (sin acceso a datos), saltando los de nube (REQ-010);
  la atribución de un archivo con varios enlaces es determinista (la primera ruta en orden ordinal).
  - Request: derived: un `node_modules` de pnpm o `uv\cache` liberan mucho menos de lo que suman (research-state-of-art §3.3, disk-inventory §1); derived: `FILE_ID_EXTD_DIR_INFO` no trae `NumberOfLinks` (plan-review-1, I9)
  - Verify: test con una carpeta de 100 MiB cuyos archivos tienen hardlinks fuera de la raíz escaneada: estimación 0 B; y otra sin hardlinks externos: 100 MiB; dos escaneos del mismo árbol atribuyen cada enlace a la misma ruta

- **REQ-022** — En el MVP son accionables las reglas sin `requires_admin` y con riesgo `seguro` o `revisar`, y solo
  sobre candidatos de unidades fijas: en una unidad extraíble o USB (REQ-001) todo candidato es informativo. Entre
  ellas, la app ejecuta las de método `delete` o `recycle` y las `command` con `program`/`argv` (REQ-024); las
  `command` con `guide_only` muestran su texto `command` como guía para copiar (con botón «Copiar»), sin
  ejecutarlo. Las de `requires_admin` y las `peligroso` son informativas: se muestran con tamaño, explicación y
  la acción oficial como texto para copiar o como enlace a la página de Configuración de Windows que la abre
  (`ms-settings:`), sin botón de ejecutar. El botón «Abrir Configuración» existe solo si la regla trae
  `settings_uri` (`ms-settings:` seguido solo de `a-z`, `0-9` y `-`, validado al cargar las reglas); el comando
  `open_settings` recibe el id del candidato, lee la página de **su regla** en el backend y la abre con
  `ShellExecuteW`, y el frontend nunca manda la cadena.
  - Request: derived: el MVP corre sin admin y la limpieza con admin va al ayudante de la fase 2 (research.md, «Decisiones de alcance»); derived: decisión del usuario del 2026-12-02 (ronda 1b): las limpiezas oficiales de `npm`, `pnpm` y `yarn` sí se ejecutan, sin pasar por su `.cmd` (REQ-024, REQ-074); derived: decisión del usuario del 2026-12-02 (plan-review-2, hallazgo 3): `angular-cache` pasa a método `delete` sin ejecutar `ng`; derived: decisión del usuario del 2026-12-02 (plan-review-2, hallazgo 14): las reglas solo actúan en discos fijos
  - Verify: test del motor de reglas con el seed real (recuento revalidado con script el 2026-12-02): 30 accionables, de las que 25 son ejecutables (18 `delete`/`recycle` + 7 `command`: `uv-cache`, `npm-cache`, `pnpm-store-prune`, `yarn-cache`, `pip-cache`, `nuget-cache`, `cargo-registry`) y 5 solo guía (`playwright-browsers`, `huggingface-cache`, `jetbrains-toolbox`, `jetbrains-caches`, `recycle-bin`), y 17 solo informativas + test con los mismos candidatos en una unidad extraíble simulada: todos informativos

- **REQ-023** — Por defecto solo se preseleccionan los candidatos `seguro`; los `revisar` exigen marcarlos uno a uno.
  - Request: derived: niveles de riesgo y nada destructivo por defecto (research-user-feedback, lecciones 1 y 4)
  - Verify: test de componente de la vista previa con candidatos de ambos niveles

- **REQ-024** — Una regla `command` ejecutable lanza solo una herramienta de la lista permitida compilada (`uv`,
  `pip`, `dotnet`, `cargo-cache`, `npm`, `pnpm`, `yarn`; `ng` ya no está, hallazgo 3 de plan-review-2), con exactamente el `argv` fijo de la regla
  incrustado en el binario, nunca con texto variable ni del usuario. Cada herramienta tiene en esa lista su forma
  de lanzarse: un `.exe` directo, `node.exe` con el JS de entrada del paquete (REQ-074) o `python.exe` aislado
  con el paquete `pip` verificado (REQ-074, REQ-077).
  Los programas se buscan con una búsqueda propia, no con `SearchPathW` ni con la de `CreateProcess`: solo en los
  directorios absolutos del `PATH` (se descartan los relativos y los vacíos, y nunca se mira el directorio actual
  ni el de la app); un `.cmd`, `.bat` o `.ps1` nunca se lanza, así que `cmd.exe` no entra en la cadena. Antes de
  lanzar, la herramienta pasa la verificación de REQ-073 a REQ-076. La vista previa muestra la ruta absoluta del
  ejecutable, la del JS de entrada si la hay, la línea exacta y el estado de verificación. El proceso se lanza sin
  shell, sin heredar handles (solo `stdin` nulo y las tuberías de `stdout`/`stderr`), sin consola visible
  (`CREATE_NO_WINDOW`), con tiempo máximo y con el entorno y la carpeta de trabajo de REQ-077, nunca los
  heredados. Si la herramienta no se encuentra, la regla queda como guía con su texto `command`.
  - Request: derived: las reglas semilla limpian con `uv cache prune`, `npm cache clean --force`, etc. (docs/rules/disk-rules-seed.json); derived: decisión del usuario del 2026-12-02 (ronda 1b): las limpiezas oficiales de `npm`, `pnpm`, `yarn` y `ng` se ejecutan con argumentos fijos compilados y el programa resuelto solo desde directorios absolutos del `PATH` [SUSTITUIDA en lo de `ng`: `ng` sale de la lista por decisión del 2026-12-02 (plan-review-2, hallazgo 3); la lista vigente es la del texto del requisito]
  - Verify: test con un ejecutable falso en un `PATH` temporal (argv recibido exacto, sin shell, sin ventana, sin handles heredados); test con solo un `npm.cmd` falso en el `PATH` → el `.cmd` nunca se lanza; test con un `uv.exe` en el directorio actual y en una entrada relativa del `PATH` → no se ejecuta; test de que la vista previa trae ruta absoluta, línea exacta y estado; tiempo máximo → proceso matado; review de que ningún camino invoca `cmd.exe` o `powershell.exe` + (corrección de la 0.3.0, PC del usuario del 2026-12-12: con `pip` instalado solo para el lanzador `py`, «Revisar limpieza» no se abría) test de `build_preview` con una herramienta que no se encuentra → el plan se construye con los demás candidatos y la regla sale en `skipped` con motivo `tool_not_found`; si se saltan todos, la revisión se abre sin plan; la tarea programada salta esa regla con aviso y limpia el resto + tests del buscador de `pip` sobre un sistema de archivos y un entorno simulados, uno por camino, en este orden: `pip.exe`/`pip3.exe` del `PATH` → el `python.exe` de su instalación; lanzador `py` presente → intérpretes PEP 514; `python.exe`/`python3.exe` del `PATH` saltando los alias de `%LOCALAPPDATA%\Microsoft\WindowsApps` y los ejecutables vacíos; `%LOCALAPPDATA%\Programs\Python\Python3*` del más nuevo al más viejo; `site-packages` de usuario de `%APPDATA%\Python\Python3XY`; PEP 514 sin lanzador; nunca un directorio excluido ni una ruta relativa; nada se ejecuta para buscar y lo que se lanza sigue siendo `python.exe` aislado (threat-model §12, F5-26) + test de componente: la revisión se abre con el aviso de la regla saltada bajo la cabecera, y el error de una revisión que no se abre sale junto al botón «Revisar limpieza»

- **REQ-025** — Las reglas de proyectos (`node-modules-projects`, `angular-cache` y similares) solo proponen una
  carpeta si su proyecto contiene el manifiesto que la genera (por ejemplo `package.json` junto a `node_modules`,
  o `angular.json` junto a la carpeta `.angular` de `.angular\cache`).
  - Request: derived: borrar carpetas de proyecto sin comprobar su origen rompe proyectos (research-state-of-art §5, detección de basura de desarrollo); derived: `angular-cache` pasa a borrar la carpeta en vez de ejecutar `ng` (plan-review-2, hallazgo 3)
  - Verify: test con un `node_modules` con y sin `package.json` hermano + test con un `.angular\cache` con y sin `angular.json` junto a `.angular`

### Seguridad del borrado

- **REQ-026** — Toda limpieza pasa por una vista previa que lista cada ruta, su tamaño y la acción (papelera,
  borrado definitivo según REQ-050, comando) y no ejecuta nada hasta que el usuario confirma. La vista previa se
  guarda en el backend como un plan con id; la orden de ejecutar que llega por IPC solo lleva el id del plan y
  los ids de los candidatos elegidos (y, para REQ-050, qué candidatos van a borrado definitivo), nunca rutas,
  patrones ni comandos. El backend rechaza con `Rejected` un id que no esté en el plan guardado.
  - Request: "seguridad imprescindible"; derived: por el IPC la UI podría colar rutas o el borrado definitivo (plan-review-1, B1)
  - Verify: test end-to-end: abrir la vista previa y cerrarla sin confirmar deja el árbol de prueba idéntico (hash de rutas y tamaños) + test del comando IPC `run_cleanup` con un id de candidato ajeno al plan → `Rejected` y árbol intacto + review de que el tipo de la orden IPC no tiene ningún campo de ruta

- **REQ-027** — El modo dry-run produce el mismo informe que una limpieza real (rutas, tamaños, comandos que se
  lanzarían) sin modificar ningún archivo ni lanzar ningún comando.
  - Request: derived: simulación pedida en la investigación y como decisión del usuario (research-state-of-art §4.3)
  - Verify: test: dry-run sobre un árbol de prueba con 3 reglas; árbol idéntico antes y después y el ejecutable falso de REQ-024 no recibe llamadas

- **REQ-028** — Por defecto todo se envía a la Papelera de Windows; si Windows no puede reciclar un elemento, ese
  elemento no se borra y se informa, sin caer nunca en borrado definitivo en silencio. El borrado definitivo solo
  existe en los términos de REQ-050. En particular, un elemento que no cabe en la cuota de la Papelera de su
  volumen (que con `FOFX_RECYCLEONDELETE` Windows borraría para siempre) se cancela con un
  `IFileOperationProgressSink` (o `FOF_WANTNUKEWARNING` con la respuesta «no» automática) y queda `NotRecycled`.
  - Request: "seguridad imprescindible"; decisión D2 del 2026-12-02; derived: la Papelera borra para siempre lo que supera su cuota (plan-review-1, B3)
  - Verify: test integración con `IFileOperation`: un archivo enviado aparece en la Papelera; con un fallo de reciclado simulado el archivo sigue en su sitio y el resultado es `NotRecycled` + test con un `IFileOperationProgressSink` alimentado con el aviso de «demasiado grande para la Papelera» simulado: el elemento se cancela y queda `NotRecycled` + manual (pide admin para crear y montar el VHD, así que no va en los tests automáticos; plan-review-2, hallazgo 13): en un volumen VHD de prueba con la cuota de la Papelera al mínimo y un archivo mayor que ella, el archivo sigue en su sitio y el resultado es `NotRecycled`

- **REQ-029** — Tras una limpieza a la papelera, la UI distingue «movido a la Papelera» de «liberado» y ofrece
  vaciar la Papelera como paso aparte con su propia confirmación.
  - Request: derived: mover a la papelera no libera espacio (research.md, «Risks and unknowns»)
  - Verify: test de componente del resumen de resultados + manual en la máquina del usuario

- **REQ-030** — La lista de rutas protegidas está compilada en el binario (unión de research-state-of-art §4.1 y
  disk-inventory §6), no es editable desde la app, y nada dentro de ella se borra aunque una regla la cubra.
  - Request: "Cuidado con directorios sensibles"
  - Verify: test que recorre la lista y comprueba que el motor de limpieza rechaza cada ruta + review de que no hay ajuste ni fichero que la amplíe o reduzca en tiempo de ejecución

- **REQ-031** — Justo antes de borrar cada elemento, el motor obtiene su ruta final desde un handle abierto con
  `FILE_FLAG_OPEN_REPARSE_POINT` y la vuelve a comprobar contra la lista protegida y contra la raíz de la regla;
  si no cuadra, la ruta cambió o algún componente es un reparse point, no lo borra y lo registra. Además compara
  la identidad `(VolumeSerial, FileId)` del handle con la guardada en la vista previa y exige que esté en el mismo
  volumen que la raíz de la regla (cubre las unidades montadas en carpeta), y que ese volumen sea de clase «fija»
  (REQ-001): en una unidad extraíble o USB no se borra nada. La lista protegida y la ruta final se
  comparan normalizadas igual: sin prefijo `\\?\`, nombres cortos 8.3 expandidos, mayúsculas con la tabla de NTFS
  del volumen, sin puntos ni espacios finales, y cualquier ruta con `:` de flujo alternativo (ADS) se rechaza. El
  borrado definitivo de un archivo se hace sobre ese mismo handle (`FileDispositionInfoEx` con semántica POSIX).
  - Request: "Cuidado con directorios sensibles"; derived: carrera entre la comprobación y el borrado (TOCTOU) (plan-review-1, I7)
  - Verify: test: entre la vista previa y la confirmación se sustituye una carpeta candidata por un junction hacia otra carpeta con archivos; la limpieza la salta y el destino queda intacto + test que sustituye un archivo candidato por otro con el mismo nombre (otro `FileId`) → se salta + test de normalización con `\\?\`, 8.3, mayúsculas, punto final y `:stream` frente a la lista protegida + test de la decisión con un volumen de clase «extraíble» simulado → `Rejected` sin tocar el árbol

- **REQ-032** — La limpieza nunca entra en un junction o symlink: borra el enlace como entrada (si la regla lo cubre)
  pero nunca su destino.
  - Request: derived: BleachBit borró el Escritorio al seguir junctions (research-user-feedback §3)
  - Verify: test con una carpeta candidata que contiene un junction a una carpeta externa con archivos: tras limpiar, la carpeta externa sigue completa

- **REQ-033** — La limpieza no abre, lee ni borra archivos marcados como de nube (REQ-010), y las carpetas de
  OneDrive y Google Drive son rutas protegidas, igual que las raíces de sincronización registradas en
  `SyncRootManager`. Una carpeta con algún descendiente de nube no se envía entera a la Papelera: se recorre y se
  borran solo sus elementos locales.
  - Request: derived: borrar en la carpeta de OneDrive borra la copia en la nube y OneDrive borró 47 GB al sincronizar (research-user-feedback §1.10)
  - Verify: test con archivos con los atributos de nube simulados dentro de una carpeta candidata: quedan intactos y registrados como saltados

- **REQ-034** — Cada operación (incluido el dry-run) se registra en un fichero JSON Lines local en
  `%LOCALAPPDATA%\Spacewise\operations\` con hora, regla, ruta, tamaño, acción y resultado; la UI lo muestra y
  permite exportarlo. La exportación abre el diálogo nativo «Guardar como» desde Rust (`IFileSaveDialog`) y
  escribe donde el usuario elige en ese diálogo: ninguna ruta de destino viaja por el IPC (el comando
  `export_oplog` no tiene argumentos de ruta).
  - Request: derived: registro de borrados como en midda y lección 12 (research-state-of-art §4.3, research-user-feedback); derived: una ruta de destino que llega por IPC permitiría a la UI escribir en cualquier sitio (plan-review-2, hallazgo 9)
  - Verify: test: tras una limpieza de prueba el fichero tiene una línea válida por elemento con esos campos + test del comando `export_oplog` con un doble del diálogo (trait `SaveDialog`): escribe en la ruta que devuelve el doble y cancelar no escribe nada + review de que el tipo del comando IPC no tiene ningún campo de ruta

- **REQ-035** — La app no contiene ninguna función de limpieza del registro de Windows ni borra a mano WinSxS.
  - Request: derived: Microsoft desaconseja los limpiadores de registro y WinSxS solo se reduce con DISM (research-state-of-art §4.1, §4.5)
  - Verify: review del código y de las reglas: ninguna escritura en `HKLM`/`HKCU` fuera del instalador y `winsxs` solo es informativa

### Privilegios

- **REQ-036** — El ejecutable declara `asInvoker` en su manifiesto, se instala y arranca sin aviso de UAC, y todas
  las funciones del MVP funcionan sin elevación.
  - Request: derived: decisión del usuario, la app corre sin admin (research.md, «Decisiones de alcance»)
  - Verify: cmd `mt.exe -inputresource:Spacewise.exe;#1 -out:manifest.xml` muestra `asInvoker` + manual de instalación y uso con una cuenta estándar

### i18n

- **REQ-037** — Toda cadena visible de la UI sale de catálogos `es` y `en` con las mismas claves; la app arranca en
  el idioma de Windows (español si es `es-*`, si no inglés) y se puede cambiar sin reiniciar.
  - Request: "documentación y UI en español e inglés"
  - Verify: cmd script de CI que compara las claves de ambos catálogos y falla con cadenas literales en JSX (regla de lint) + test de cambio de idioma

- **REQ-038** — Los nombres de las reglas y sus explicaciones se muestran en el idioma activo (`name_es`/`name_en`
  y sus equivalentes), y los números y fechas usan el formato del idioma.
  - Request: "documentación y UI en español e inglés"
  - Verify: test de componente de una recomendación en `es` y en `en` (nombre, `1,5 GB` frente a `1.5 GB`)

- **REQ-039** — El código, los identificadores y el nombre del proyecto están en inglés, y la documentación de
  usuario (README y guía) existe en español y en inglés.
  - Request: "Proyecto con nombre en inglés, implementación en inglés"
  - Verify: review del repositorio (README.md y README.es.md, identificadores en inglés)

### Rendimiento

- **REQ-040** — En la máquina de referencia (la del usuario, C: con 285 GiB usados y de 3,6 a 4,8 millones de
  entradas, incluido `uv\cache`), un escaneo completo de C: sin admin termina en menos de 5 minutos con caché
  fría y en menos de 2 minutos con caché caliente.
  - Request: derived: el escaneo ingenuo en PowerShell tardó ~30 min en C: completo y 265 s sin `uv\cache` (disk-inventory §7); una enumeración nativa y paralela debe ser al menos 6 veces más rápida, en línea con WizTree sin MFT y midda
  - Verify: cmd `spacewise-cli bench C:` (binario de pruebas del motor) que imprime tiempo, entradas y pico de memoria; tres ejecuciones, se toma la mediana; frío tras reiniciar

- **REQ-041** — Durante ese escaneo el pico de memoria del proceso del motor queda por debajo de 1 GB y el proceso
  de la UI (WebView2) por debajo de 500 MB.
  - Request: derived: el consumo de RAM de WizTree y SpaceSniffer en discos grandes es una queja recurrente (research-user-feedback §1.9); estimación de ~200 B por entrada × 5 M en research.md
  - Verify: cmd el mismo `spacewise-cli bench C:` reporta `PeakWorkingSetSize`; manual con el Administrador de tareas para WebView2

- **REQ-080** — Un solo disco analizado a la vez (decisión del usuario del 2026-12-03). Por memoria (REQ-041, límite de
  1 GB) el motor conserva un único resultado terminado: al terminar el análisis de otra unidad, el resultado
  anterior se descarta y su unidad lo dice en su Resumen: «Se descartó al analizar X:. Vuelve a analizarlo». Un
  escaneo cancelado o fallido nunca borra el último resultado terminado. Todas las unidades muestran siempre su
  barra de ocupación; el desglose por categorías (REQ-014) se ve solo para el disco con resultado.
  - Request: derived: decisión del usuario del 2026-12-03 («un solo disco a la vez») por el límite de memoria de REQ-041
  - Verify: test del estado del motor: analizar C: y luego D: deja solo el resultado de D: y C: queda marcada como descartada con el texto del Resumen; un escaneo de D: cancelado o fallido deja intacto el resultado de C: + test de componente de la lista de discos: barra de ocupación en todas las unidades, desglose solo en la que tiene resultado

- **REQ-042** — Los primeros resultados parciales de C: aparecen en menos de 3 s y, con el árbol ya escaneado,
  entrar en un nodo de la vista de exploración se dibuja en menos de 200 ms.
  - Request: "una muy buena UI"
  - Verify: cmd marca de tiempo del primer evento de progreso en el bench + test de rendimiento en Playwright (navegador real, no jsdom) con 40 hijos y 4 niveles: del clic al dibujo < 200 ms medido con `performance.mark`

- **REQ-043** — El escaneo de D: (653 GiB usados, mayoría de archivos grandes) termina en menos de 2 minutos con
  caché fría.
  - Request: derived: D: tardó 41 s con el escáner PowerShell podado (disk-inventory §7); el escaneo completo no podado no debe superar el triple
  - Verify: cmd `spacewise-cli bench D:`

### Empaquetado y firma

- **REQ-044** — El build genera un instalador NSIS por usuario (sin admin) cuyo instalador y `Spacewise.exe`
  llevan firma Authenticode con marca de tiempo; en desarrollo con un certificado de prueba que se verifica en
  la máquina donde se confía en él. El certificado de prueba solo existe en la máquina de desarrollo: nunca entra
  en CI ni firma un artefacto publicado, y una release de GitHub nunca se presenta como firmada si no lleva la
  firma de producción de REQ-045.
  - Request: "La app debería ir firmada cuando se genere el instalador, por seguridad"; derived: una release firmada con el certificado de prueba parecería la definitiva (plan-review-2, hallazgo 14)
  - Verify: cmd `signtool verify /pa /v` sobre el instalador y el ejecutable devuelve éxito en la máquina de desarrollo + review de `release.yml` (sin certificado de prueba ni `new-test-cert.ps1`; con la firma de producción sin configurar, las notas de la release dicen «sin firma Authenticode de producción»)

- **REQ-045** — La firma de producción usa Azure Artifact Signing mediante `signCommand` de Tauri, configurable
  por variables de entorno sin secretos en el repo. **Pendiente: depende de que el usuario decida pagar el
  servicio** (decisión D5 del 2026-12-02); hasta entonces el requisito queda preparado (configuración y
  documentación) pero no verificado, y las versiones publicadas antes de esa decisión salen sin firma de
  producción y lo dicen en sus notas de versión. **Decisión del usuario del 2026-12-02: de momento no se paga;
  se arranca con la opción gratuita** (sin firma Authenticode de producción; la firma de actualizaciones de Tauri,
  que es gratuita, sí va). La solicitud de firma gratuita para código abierto (SignPath Foundation) queda como
  opción a valorar cuando el repo sea público.
  - Request: "La app debería ir firmada cuando se genere el instalador, por seguridad"
  - Verify: review de la configuración y la guía de firma; cuando exista la cuenta, cmd `signtool verify /pa /v` en una máquina limpia sin el certificado de prueba

- **REQ-046** — Las actualizaciones usan el plugin `updater` de Tauri con firma y se publican en GitHub Releases del
  repo público (el manifiesto `latest.json` y los paquetes son assets de la release): la clave pública va en la
  configuración, la privada fuera del repo (cifrada con DPAPI y pasada por variable de entorno), y un paquete de
  actualización con la firma alterada se rechaza sin instalarse.
  - Request: "La app debería ir firmada cuando se genere el instalador, por seguridad"; decisión D3 del 2026-12-02
  - Verify: manual: servir localmente una actualización con un byte cambiado y comprobar que la app la rechaza; review de que ningún fichero versionado contiene la clave privada (Gitleaks)

- **REQ-047** — Todas las dependencias npm están fijadas a versión exacta con pnpm endurecido (`pnpm-workspace.yaml`
  con `ignoreScripts`, `minimumReleaseAge`, `allowBuilds`, `verifyStoreIntegrity`, `saveExact`), `Cargo.lock`
  está versionado, y cada dependencia directa (npm y crate) tiene puntuación de Socket ≥ 0,7 registrada.
  - Request: derived: seguridad de la cadena de suministro (research-user-feedback §1.4, lección 10) y reglas del usuario
  - Verify: cmd script que falla con rangos `^`/`~` en `package.json` + review de la tabla de puntuaciones de Socket en el plan

### Privacidad

- **REQ-048** — La app no envía datos a la red: ni telemetría, ni informes de fallos, ni rutas. La ÚNICA conexión
  saliente es la comprobación de actualizaciones de REQ-052 contra GitHub Releases (`github.com` y el dominio de
  descarga de assets al que redirige), sin identificadores del equipo ni del usuario; con las actualizaciones
  apagadas, la app no abre ninguna conexión. Esto incluye los procesos de WebView2: las conexiones propias del
  navegador (SmartScreen, comprobación de componentes, sincronización) se cortan con `additionalBrowserArgs`.
  - Request: derived: cero telemetría decidida por el usuario; las rutas son datos personales (research-state-of-art §4.7); decisión D4 del 2026-12-02; derived: WebView2 abre conexiones propias (plan-review-1, I12)
  - Verify: review (sin cliente HTTP en el motor ni en la UI, CSP de Tauri con `connect-src ipc: http://ipc.localhost` y nada más, porque el updater descarga desde Rust y la UI nunca habla con GitHub (plan-review-2, hallazgo 11), el endpoint del updater es la única URL remota del código, `additionalBrowserArgs` en `tauri.conf.json`) + manual con `netstat -b` o el Monitor de recursos filtrando por el proceso de la app y sus `msedgewebview2.exe`, durante un escaneo y una limpieza con las actualizaciones apagadas: cero conexiones

- **REQ-049** — Los datos locales (preferencias, último escaneo, registro de operaciones) se guardan solo en
  `%LOCALAPPDATA%\Spacewise\` (o en `data\` junto al `.exe` en la versión portable con el fichero `portable`,
  REQ-079) y la app ofrece borrarlos desde Ajustes. Limitación conocida: en la versión instalada el perfil
  de WebView2 (`%LOCALAPPDATA%\io.github.spacewise.app\EBWebView`, caché y cookies del WebView, sin datos
  de escaneo) vive fuera de esa carpeta y «Borrar datos locales» no lo borra; en la portable va dentro de `data\`
  y se borra con ella.
  - Request: derived: las rutas de archivos de usuario son datos personales (research-state-of-art §4.7)
  - Verify: test de la ruta de datos + manual de «Borrar datos locales»

### Borrado definitivo, licencia, actualizaciones y compatibilidad (decisiones del 2026-12-02)

- **REQ-050** — El borrado definitivo (sin pasar por la Papelera) solo se ofrece para los candidatos de reglas
  accionables de método `delete` o `recycle` con `risk` = `seguro` y `regenerates` = `true` (las de método
  `command` nunca lo ofrecen: borra la propia herramienta), nunca está preseleccionado y exige doble confirmación: un primer
  diálogo de la app que lista lo que se borrará para siempre y su tamaño, y un segundo que pide una acción explícita
  distinta del primer clic (marcar «Entiendo que no se puede deshacer» y pulsar «Borrar definitivamente»). Esa
  segunda confirmación es un diálogo nativo de Windows (`TaskDialogIndirect`) que abre el backend en Rust cuando
  `run_cleanup` llega con `permanent_ids` no vacío, con el número de elementos y el tamaño sacados del plan
  guardado, la casilla de verificación del propio diálogo y «Cancelar» como botón por defecto; el código de la
  interfaz no puede pulsarlo, y sin esa confirmación nativa el motor no borra nada de forma definitiva. Cualquier otro candidato va siempre a la Papelera, y el motor de limpieza rechaza una orden
  de borrado definitivo para una regla que no cumpla esas dos condiciones aunque le llegue desde la UI: el motor
  busca la regla por su id en el seed incrustado en el binario y decide con esos datos, nunca con un flag que
  venga por IPC.
  - Request: "seguridad imprescindible"; decisión D2 del 2026-12-02; derived: el flag de borrado definitivo no puede venir de la UI (plan-review-1, B1); derived: el test debe fijar el recuento de reglas que lo admiten y excluir las `command` (plan-review-2, hallazgo 12); derived: decisión del usuario del 2026-12-02: la confirmación que protege va en un diálogo nativo de Windows que la UI no puede pulsar (modelo de amenazas, F1-6)
  - Verify: test del motor con el seed real (recuento revalidado con script el 2026-12-02): exactamente 14 reglas accionables `delete`/`recycle` con `seguro` + `regenerates` aceptan `PermanentDelete` (`angular-cache`, `d3d-shader-cache`, `nvidia-dxcache`, `wsl-crashes`, `user-temp`, `crashdumps`, `thumbcache`, `chrome-cache`, `edge-cache`, `vscode-cache`, `chat-app-caches`, `spotify-cache`, `steam-shadercache`, `node-modules-projects`), las 5 `command` ejecutables con `seguro` + `regenerates` no lo ofrecen, y el resto devuelve `Rejected` sin tocar el árbol de prueba + test del backend con un doble del diálogo nativo: `run_cleanup` con `permanent_ids` y el doble devolviendo «Cancelar» o sin la casilla → nada se borra de forma definitiva; con la casilla y «Borrar definitivamente» → se borra + test de componente: la opción no aparece en candidatos `revisar`

- **REQ-051** — El proyecto es código abierto con licencia MIT en un repo público de GitHub: el repo lleva
  `LICENSE` (MIT), los manifiestos (`Cargo.toml` de cada crate y `package.json`) declaran `MIT`, y el repo no
  contiene secretos ni datos personales (rutas reales del usuario, inventarios con nombres propios). El
  inventario del disco del usuario vive en `docs/private/`, que está en `.gitignore`; `.sdd/` se versiona como
  registro público del diseño, saneado (`%USERPROFILE%` o `<user>` en vez del nombre real). El código saca las
  rutas del usuario del entorno, nunca de literales.
  - Request: derived: decisión D3 del usuario del 2026-12-02 (código abierto MIT); derived: decisión de la sesión principal del 2026-12-02 sobre plan-review-1, B6
  - Verify: review del repo (`LICENSE`, campo `license` de los manifiestos) + cmd escaneo de secretos (Gitleaks o GitGuardian) sin hallazgos antes de publicar + cmd `git check-ignore docs/private/disk-inventory.md` lo ignora + cmd check de CI que falla si un fichero versionado contiene `C:\Users\<nombre>` con un nombre distinto de un marcador

- **REQ-052** — Al arrancar, si las actualizaciones están activadas (lo están por defecto), la app comprueba en
  segundo plano si hay una versión nueva en GitHub Releases; si la hay, pregunta al usuario antes de descargar e
  instalar nada, y nunca instala sin su confirmación. En Ajustes se puede apagar la comprobación; apagada, la app
  no hace ninguna petición de red. Un fallo de red en la comprobación no muestra error bloqueante.
  - Request: derived: decisión D4 del usuario del 2026-12-02 (actualizaciones al abrir, avisando)
  - Verify: test del módulo de actualización con un servidor local simulado (pregunta antes de instalar; rechazo = nada descargado; apagado = cero peticiones) + manual con `netstat` y la comprobación apagada

- **REQ-053** — La app y el instalador soportan Windows 10 22H2 (compilación 19045) o posterior y Windows 11, solo
  de 64 bits (x64); el instalador NSIS por usuario rechaza con un mensaje claro un sistema anterior o de 32 bits.
  - Request: derived: decisión D5 de la sesión del 2026-12-02 (sistema mínimo e instalador)
  - Verify: review de la configuración del instalador (comprobación de versión y arquitectura) + manual de instalación en la máquina del usuario (Windows 11 x64)

### Versión portable (decisión del usuario del 2026-12-02: «portable sin tareas»)

- **REQ-079** — Cada release publica, además del instalador, un zip portable `Spacewise-<versión>-portable-x64.zip`
  con `Spacewise.exe`, `spacewise-cli.exe`, `LICENSE` y un `LEEME.txt`/`README.txt` en los dos idiomas, sin el
  fichero `portable` (lo crea el usuario). Los dos `.exe` del zip son los mismos binarios endurecidos y firmados
  del instalador (REQ-044, REQ-045, REQ-059) y el zip va en `SHA256SUMS` y con su firma `.sig` de la clave del
  updater (REQ-046). El `LEEME` pide descomprimirlo en una carpeta propia y vacía. La versión portable cumple
  estas reglas:
  - **Datos**: van a `%LOCALAPPDATA%\Spacewise\` como la instalada, salvo que junto al `.exe` exista un fichero
    regular llamado `portable` (no carpeta ni reparse point); entonces todos los datos de REQ-049 y REQ-060
    (ajustes, último escaneo, registro de operaciones, log, historial) y la carpeta de datos de WebView2 van a
    `data\` junto al `.exe`. La app y el CLI deciden la carpeta de datos con la misma función, una sola vez al
    arrancar. Al crear `data\`, y en cada arranque, la app le pone una DACL protegida (sin herencia; control
    total solo para el usuario actual y SYSTEM). `data\` da el error `DataDirUnavailable` con su motivo, y la app
    lo muestra y sale sin volver en silencio a `%LOCALAPPDATA%`, si: no se puede crear, es un reparse point, es un
    fichero o no admite escritura (se prueba escribiendo un fichero temporal). Proteger `data\` es de mejor esfuerzo:
    con otro dueño, con ACE de escritura para otro SID, si no se puede proteger o si el volumen no tiene ACL
    persistentes (`GetVolumeInformationW` sin `FILE_PERSISTENT_ACLS`, p. ej. una USB en FAT32 o exFAT) la app
    arranca igual y solo deja un `tracing::warn`. **Decisión del usuario del 2026-12-03: el portable no bloquea por
    permisos ni por el volumen desde donde se ejecuta; lo que exige NTFS es el disco que se escanea.** Tampoco
    comprueba los permisos de la carpeta del `.exe`: arranca desde cualquier carpeta (Escritorio, Descargas, una USB). Las carpetas de trabajo temporales de las herramientas externas
    (`run\<uuid>\`, REQ-077) siguen en `%LOCALAPPDATA%\Spacewise\run\` en los dos modos, porque las
    comprobaciones de carpetas antecesoras de REQ-077 se diseñaron para esa ruta. «Borrar datos locales»
    (REQ-049) borra la carpeta de datos del modo activo sin seguir reparse points; en modo portable con los datos
    en `%LOCALAPPDATA%` no toca `scheduled\` (definiciones e historial de la instalada) y el diálogo lo dice. Un
    fichero de ajustes con una versión de formato mayor que la que entiende la app se abre en solo lectura y no
    se reescribe. En la app instalada también borra el perfil de WebView2 (`%LOCALAPPDATA%\<identificador de
    tauri.conf.json>`, sin seguir reparse points y sin tocar nada fuera de esa carpeta); como WebView2 bloquea
    ficheros mientras la ventana está abierta, lo que no se pueda borrar queda marcado con el fichero
    `pending-webview-cleanup` en la carpeta de datos y el siguiente arranque lo termina antes de crear la ventana.
    En portable el perfil vive en `data\` y ya se borra con él.
  - **Sin tareas programadas**: la versión portable no registra, modifica ni borra tareas del Programador
    (REQ-066 a REQ-072): la UI no muestra la sección de programación, los comandos IPC de programación devuelven
    un error tipado `UnsupportedInPortable`, y el CLI portable rechaza `tasks` y la ejecución de una definición de
    tarea con un error de uso, sin tocar el Programador. Instalada o portable se decide del lado seguro:
    `is_installed` compara la carpeta del `.exe` con `InstallLocation` de la clave de desinstalación de `HKCU`
    (solo lectura) por igualdad exacta sin distinguir mayúsculas, tras quitar comillas y barra final y normalizar
    las dos rutas con `GetFinalPathNameByHandleW`; si la clave falta, no se puede leer o no coincide, el modo es
    portable. La corrección de ruta de REQ-070 solo apunta a `InstallLocation\spacewise-cli.exe`, nunca a la
    ruta del proceso en marcha.
  - **Actualizaciones solo como aviso**: con la comprobación activada (REQ-052, misma opción y mismo
    comportamiento ante fallos de red), la portable consulta `latest.json` con las mismas reglas de REQ-058
    (HTTPS, dominios de GitHub, sin downgrade) y, si hay una versión mayor, muestra un aviso con el número de
    versión y un botón que abre en el navegador predeterminado la página de releases del repo. Esa URL es una
    constante compilada (nunca una URL que venga de `latest.json`), se abre desde Rust con `ShellExecuteW` sin el
    plugin `opener` (REQ-057), y la portable nunca descarga ni instala nada.
  - **DLL**: además de REQ-059, en modo portable la carpeta del `.exe` no se añade a la búsqueda de DLL (la
    carpeta puede ser cualquiera, p. ej. Descargas).
  - **Sin rastro fuera de su carpeta y de `%LOCALAPPDATA%\Spacewise\`**: no escribe claves propias en el
    registro de Windows (`HKCU\Software\Spacewise`, `Run`, `Uninstall`, `HKCU\Software\Classes`,
    `AppUserModelId`), no crea accesos directos, ni entradas de inicio, ni asociaciones de archivo, ni las
    carpetas por defecto de Tauri y WebView2 (`%LOCALAPPDATA%\<identifier>\`, `%APPDATA%\<identifier>\`). Las
    escrituras que hace Windows por su cuenta (BAM, MuiCache, AppCompat) no cuentan.
  - **WebView2**: si no está instalado (posible en Windows 10), la app lo detecta antes de crear la ventana y
    muestra un mensaje nativo que explica cómo instalarlo, sin fallar en silencio.
  - **Coexistencia con la instalada**: la portable comparte con la instalada el mutex de limpieza de REQ-078 y
    la instancia única por usuario, así que no limpian a la vez. No toma el mutex `cli-running` de REQ-072: solo
    lo toma el CLI cuya ruta es la instalada, porque solo el instalador lo espera, y así una portable en marcha
    no bloquea la actualización ni la desinstalación.
  - Request: "portable sin tareas"; decisión del usuario del 2026-12-02 (zip firmado con `spacewise.exe` + `spacewise-cli.exe`; sin tareas programadas; actualizaciones solo como aviso con enlace; datos en `%LOCALAPPDATA%` salvo que exista un fichero `portable` junto al `.exe`, entonces en `data\` a su lado); derived: DACL propia de `data\`, detección del lado seguro, `cli-running` y DLL junto al exe (revisión adversarial de REQ-079 del 2026-12-02)
  - Verify: test de la función de carpeta de datos con raíz inyectada (sin `portable` → `%LOCALAPPDATA%` simulado; con `portable` fichero → `data\` junto al exe; con `portable` carpeta o reparse point → modo instalado; carpeta del programa abierta a otras cuentas, o volumen sin ACL → arranca; `data\` se protege como mejor esfuerzo (aviso en el registro); `DataDirUnavailable` solo si `data` es un punto de reanálisis, un fichero o no admite escritura, nunca `%LOCALAPPDATA%`; las unidades no NTFS se listan como no escaneables) + test de ACL: `data\` creado dentro de una carpeta con «Todos: Modificar» queda sin ACE para Todos ni herencia + test de `is_installed` (carpeta igual con otra caja → instalada; `...\Spacewise-portable`, `InstallLocation` entre comillas o con barra final que no coincide, clave ausente → portable) + test del CLI en modo portable: `tasks remove-all` y la ejecución de una tarea → error de uso sin llamar al doble del Programador; un CLI portable en marcha y `wait-idle` → 0 + test del módulo de actualización en modo portable con el servidor local simulado: versión mayor → aviso con la URL constante, cero descargas del paquete; versión igual o anterior → nada + test de «Borrar datos locales» con `data\` que contiene un junction hacia una carpeta de prueba: la carpeta de destino queda intacta; en modo portable con datos en `%LOCALAPPDATA%`, `scheduled\` sigue intacto + test de ajustes con versión de formato mayor → no se reescriben + test de `webview_check` con el detector simulado: sin WebView2, mensaje y ninguna ventana + review del job de release (zip con los binarios firmados, sin fichero `portable`, en `SHA256SUMS`, con `.sig`) + review: búsqueda de `RegSetValue|RegSetKeyValue|RegCreateKey|RegDeleteKey|winreg::|set_value|create_subkey` en `crates/` y `src-tauri/` sin usos fuera del instalador y `Cargo.lock` sin crates de registro + manual en la PC del usuario: descomprimir en una carpeta, crear `portable`, escanear y limpiar un candidato `seguro`; `data\` tiene los datos y `data\EBWebView`, `%LOCALAPPDATA%\Spacewise\` no tiene ajustes ni registro nuevos y no existen `%LOCALAPPDATA%\<identifier>\` ni `%APPDATA%\<identifier>\`; Procmon filtrado por `Spacewise.exe`, `spacewise-cli.exe` y sus `msedgewebview2.exe` sin escrituras bajo `HKCU\Software\Spacewise`, `Run`, `Uninstall`, `HKCU\Software\Classes` ni `AppUserModelId`; sin `portable`, los datos van a `%LOCALAPPDATA%`

### Seguridad de la aplicación (petición del usuario del 2026-12-02)

Cita del usuario: «el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura».

- **REQ-055** — Existe un modelo de amenazas escrito en `docs/security/threat-model.md` (español) y
  `docs/security/threat-model.en.md` (inglés) con los activos (archivos del usuario, rutas, registro de
  operaciones, clave del updater, binario instalado), las fronteras (WebView ↔ IPC ↔ motor, updater, instalador,
  sistema de archivos) y los atacantes (archivo o carpeta con nombre malicioso, otro proceso local sin admin,
  release o dependencia comprometida, red, herramienta externa manipulada o suplantada en el `PATH`), y cada
  amenaza apunta al requisito y la tarea que la mitigan. Dice con honestidad el alcance de la verificación de
  herramientas (REQ-073 a REQ-076): protege de herramientas manipuladas o suplantadas en el `PATH`, no de un
  atacante que ya ejecuta código con la cuenta del usuario, y anota los riesgos residuales: la configuración de
  usuario de cada herramienta (REQ-077), la biblioteca estándar de Python y las DLL del SDK de .NET, que se
  cargan sin verificar (por eso solo se usan si su carpeta no admite escritura del usuario, REQ-077), y la
  configuración heredable en `%USERPROFILE%.npmrc`. La mitigación de TOCTOU en los ficheros del paquete JS
  (handles abiertos sin compartir escritura ni borrado hasta que acaba el hijo, REQ-074) figura como mitigación,
  no como riesgo residual; queda como residual solo `node.exe` y la propia carpeta de la herramienta frente a un
  administrador. Se escribe antes del puente IPC y se revisa en el cierre.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: review del documento en los dos idiomas: cada frontera y cada atacante tienen al menos una amenaza con su mitigación y su REQ

- **REQ-056** — El WebView está endurecido: CSP estricta sin `unsafe-eval` ni `unsafe-inline` en `script-src`,
  sin contenido remoto (solo `self` y el protocolo de Tauri; `connect-src ipc: http://ipc.localhost`, sin ningún
  dominio de GitHub, según REQ-048), devtools apagadas en
  el build de release, navegación a otras URL y `window.open` bloqueados, y ningún `dangerouslySetInnerHTML` ni
  `innerHTML` en el código. Los nombres de archivo y las rutas se muestran siempre como texto escapado, también en
  tooltips, SVG, `title` y `aria-label`, y los caracteres de control y de dirección bidi (RLO, LRI…) se muestran
  neutralizados.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: test de componente y de Playwright con nombres de archivo como `<img src=x onerror=alert(1)>`, `{{7*7}}`, `${x}` y uno con U+202E: se muestran literales, sin ejecutar ni reordenar, en la lista, el explorador, el tooltip y la vista previa + cmd regla de ESLint que prohíbe `dangerouslySetInnerHTML`/`innerHTML` + review de la CSP y de `devtools` en `tauri.conf.json`

- **REQ-057** — Tauri corre con mínimo privilegio: las capabilities solo permiten los comandos propios de la app,
  sin los plugins `fs`, `shell`, `http` ni `opener`, y solo para la ventana principal; cada comando IPC valida en
  Rust todos sus argumentos (tamaño máximo de cadenas y listas, ids existentes, valores de enum) antes de usarlos
  y devuelve un error tipado si no cumplen; se usa el patrón de aislamiento de Tauri (`isolation`) si la revisión
  del modelo de amenazas lo justifica, y si no, la decisión queda escrita con su motivo.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: test de cada comando IPC con argumentos fuera de límite (cadena de 1 MB, lista de 10⁶ ids, enum desconocido, id inexistente) → error tipado sin efectos + review de `src-tauri/capabilities/` y de `Cargo.toml`/`package.json` (sin esos plugins)

- **REQ-058** — El updater verifica la firma del paquete antes de instalarlo, solo descarga por HTTPS de
  `github.com` y del dominio de assets de GitHub Releases, nunca instala una versión igual o anterior a la
  instalada (sin downgrade), y la clave privada de firma nunca está en el repo: vive como secreto cifrado de CI y,
  en local, cifrada con DPAPI.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: test con el servidor local simulado: `latest.json` con una versión anterior → no ofrece instalar; URL `http://` o de otro dominio → rechazada + manual de REQ-046 (firma alterada rechazada) + cmd Gitleaks sin la clave privada en el repo

- **REQ-059** — La instalación y el binario resisten la carga de DLL ajenas: se instala por usuario en una carpeta
  sin permisos de escritura para otros usuarios, el proceso llama a `SetDefaultDllDirectories` con
  `LOAD_LIBRARY_SEARCH_SYSTEM32` (más su propia carpeta solo para sus DLL) al arrancar y quita el directorio actual
  de la búsqueda (`SetDllDirectoryW("")`), y los binarios publicados van firmados (REQ-044) y compilados con CFG y
  ASLR (`/guard:cf`, `/DYNAMICBASE`, `/HIGHENTROPYVA`). Como las importaciones estáticas se cargan antes de
  `SetDefaultDllDirectories`, los dos `.exe` se enlazan con `/DEPENDENTLOADFLAG:0x800` (sus importaciones estáticas
  solo se buscan en System32) y con `/DELAYLOAD` para las DLL que no son KnownDLLs; en la versión portable la
  carpeta del `.exe` no se añade a la búsqueda (REQ-079).
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"; derived: DLL plantada junto al `.exe` portable (revisión adversarial de REQ-079)
  - Verify: cmd `dumpbin /headers` sobre `Spacewise.exe` y `spacewise-cli.exe` muestra `Guard`, `Dynamic base`, `High Entropy VA` y `DependentLoadFlag 800` + test con un `version.dll` canario junto al `.exe` copiado a una carpeta temporal: no se carga + test de arranque que comprueba la política de búsqueda de DLL del proceso + manual: `icacls` sobre la carpeta de instalación sin escritura para otros usuarios

- **REQ-060** — Los datos locales (resultados del escaneo, registro de operaciones, ajustes, log) viven solo en
  `%LOCALAPPDATA%\Spacewise\` con la ACL heredada del perfil del usuario (sin permisos para otros usuarios), o en el `data\` portable de
  REQ-079 con su DACL protegida propia, no
  contienen secretos ni telemetría, el log y el registro de operaciones rotan con tamaño máximo (10 MB por fichero,
  5 ficheros), y Ajustes ofrece borrarlos (REQ-049).
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: test de rotación (al pasar 10 MB se abre un fichero nuevo y nunca hay más de 5) + test de que la carpeta de datos se crea sin ACE explícitas para otros usuarios + review de que nada escrito incluye tokens ni identificadores del equipo

- **REQ-061** — El código Rust limita el `unsafe` a un módulo FFI acotado por crate (`ffi`), revisado y con un
  comentario `SAFETY` en cada bloque; el resto de módulos y los crates sin FFI llevan `#![forbid(unsafe_code)]`
  o `#![deny(unsafe_code)]` con la excepción solo en `ffi`. No hay `unwrap`/`expect` en caminos de producción
  alcanzables con entrada externa (nombres de archivo, seed, ajustes, IPC); los panics se capturan en la frontera
  IPC y vuelven como error sin cerrar la app. El motor tiene límites ante árboles patológicos: rutas de más de
  32 767 caracteres, profundidad máxima configurable, millones de entradas sin crecer por encima de REQ-041, y
  bucles de reparse points sin recursión infinita.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: cmd `cargo clippy -- -D clippy::unwrap_used -D clippy::expect_used` en los crates de producción + cmd búsqueda de `unsafe` fuera de los módulos `ffi` (cero) + test de un comando IPC que provoca un panic → error devuelto y la app sigue + test con un árbol sintético de 1 000 niveles y una ruta de más de 32 767 caracteres: el escaneo termina y marca el nodo como truncado

- **REQ-062** — Toda entrada no confiable se valida con límites: el seed (tamaño máximo 1 MB, como mucho 500
  reglas, longitudes máximas de campos), el fichero de ajustes (tamaño máximo 256 KB, rutas de marcadores según
  REQ-020) y cualquier JSON que lea la app (tamaño máximo antes de parsear); un fichero que no cumple se rechaza
  con su motivo y la app sigue con los valores por defecto.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: test con un fichero de ajustes de 10 MB, otro con JSON mal formado y otro con un marcador inválido: se rechazan con motivo y la app arranca con los valores por defecto + test del cargador del seed con un seed de 2 MB → rechazado

- **REQ-063** — La cadena de suministro está controlada: `cargo-deny` (o `cargo-audit`) y `pnpm audit` corren en CI
  y fallan con avisos de seguridad conocidos; cada dependencia directa tiene Socket ≥ 0,7 (REQ-047); versiones
  exactas y lockfiles versionados; las GitHub Actions van fijadas por SHA de commit y el `GITHUB_TOKEN` tiene
  permisos mínimos (`contents: read` por defecto en cada workflow; escritura solo en el job de release y, con
  `contents: write` y `pull-requests: write`, en el único job que abre el PR de la tabla de hashes de REQ-075); un
  PR abierto con el `GITHUB_TOKEN` no dispara CI, así que antes de fusionarlo se lanza la CI a mano
  (`workflow_dispatch` sobre su rama) y nunca se fusiona solo; las releases son reproducibles en CI y publican
  sumas SHA-256 de cada artefacto y un SBOM CycloneDX.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"; derived: el job que abre el PR de la tabla necesita permisos de escritura acotados y su PR no dispara CI (plan-review-2, hallazgo 6)
  - Verify: cmd script de CI que falla si un `uses:` no está fijado por SHA, si falta `permissions:` o si un job distinto del de release y del de la tabla pide escritura + cmd `cargo deny check` y `pnpm audit --audit-level=moderate` en verde + review de la release: `SHA256SUMS` y `sbom.cdx.json` publicados

- **REQ-064** — Con instancia única, los argumentos de línea de comandos que llegan de una segunda instancia solo
  sirven para traer al frente la primera: no se interpretan como rutas, órdenes ni URL.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: test del manejador de segunda instancia con argumentos como `C:\`, `--clean` y `spacewise://run`: solo enfoca la ventana y no llama a ningún comando

- **REQ-065** — El repo publica una política de divulgación de vulnerabilidades en `SECURITY.md` (español e
  inglés): cómo informar en privado (GitHub Security Advisories), qué versiones reciben parches y plazos de
  respuesta.
  - Request: "el tema de la seguridad no solo es en el borrado, sino en toda la app, que sea segura"
  - Verify: review de `SECURITY.md` en los dos idiomas y de que la opción de informes privados está activa en el repo

### Limpieza programada sin proceso residente (petición del usuario del 2026-12-02)

Cita del usuario: «ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario
tener la app corriendo con el inicio automático en windows para que eso funcione».

- **REQ-066** — El motor (`scanner`, `rules`, `cleaner`) es una librería que comparten la app Tauri y un binario
  headless `spacewise-cli` con los subcomandos `scan`, `plan`, `clean`, `bench` y `tasks remove-all` (lo usa el
  desinstalador, REQ-072), sin WebView, sin ventana y sin
  proceso residente. El CLI usa el mismo seed incrustado, la misma lista protegida, la misma revalidación
  (REQ-031) y el mismo registro de operaciones (REQ-034) que la app; `clean` solo ejecuta un plan creado por
  `plan` o la definición de una tarea programada, nunca rutas sueltas de la línea de comandos.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"
  - Verify: test del CLI con la guarda de sandbox de `testkit`: `scan`, `plan` y `clean` sobre un árbol temporal dejan el resultado esperado y una línea de registro por elemento; `clean` con una ruta como argumento → error de uso sin tocar nada + review de que `spacewise-cli` no depende de `tauri` ni de WebView2

- **REQ-067** — La limpieza programada se registra en el Programador de tareas de Windows como tarea del propio
  usuario, sin admin, en la subcarpeta `\Spacewise\<SID del usuario>\` (creada con una DACL protegida solo para el usuario, SYSTEM y Administradores; si ya existe con otro dueño, se rechaza; `<UserId>` de cada tarea igual al usuario actual), con nivel de ejecución mínimo (`LeastPrivilege`) y tipo de
  inicio de sesión «solo cuando el usuario ha iniciado sesión» (`TASK_LOGON_INTERACTIVE_TOKEN`), sin contraseña
  guardada y con «ejecutar lo antes posible si se perdió una ejecución». No se usa S4U porque un usuario estándar
  no tiene el derecho «Iniciar sesión como proceso por lotes» que exige, y porque sin sesión interactiva no se
  puede mostrar la notificación de REQ-069. La acción de la tarea lanza `spacewise-cli clean --task <id>` (comprobado con el lector de argumentos real del
  CLI; un error de uso deja un resultado `Invalid`); la definición (reglas, modo, umbral) se lee del fichero de tareas validado según REQ-062.
  Las tareas se crean con la API COM `ITaskService` (o registrando un XML generado con tipos), nunca componiendo
  una línea de `schtasks` con texto del usuario. La definición completa fija además: `MultipleInstancesPolicy` =
  `IgnoreNew` (una ejecución nueva no arranca si la anterior sigue), `ExecutionTimeLimit` (2 h por defecto),
  `DisallowStartIfOnBatteries` y `StopIfGoingOnBatteries` activados, y `Hidden`. `spacewise-cli.exe` se compila
  con subsistema `windows` (no abre ventana de consola al lanzarlo la tarea) y, cuando lo ejecuta una persona
  desde una terminal (`bench`, `tasks`), se engancha a la consola del padre con `AttachConsole(ATTACH_PARENT_PROCESS)`.
  El código de programación vive en un crate sin Tauri (`crates/scheduler`) que comparten la app y el CLI.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"; derived: la definición de la tarea debe ser completa (instancias, tiempo, batería, sin consola) (plan-review-2, hallazgo 8); derived: el desinstalador debe poder borrar las tareas sin la app Tauri (plan-review-2, hallazgo 7)
  - Verify: test del módulo de programación con un doble del trait `TaskScheduler` (definición esperada: carpeta, `LogonType`, `RunLevel`, `StartWhenAvailable`, `MultipleInstancesPolicy` = `IgnoreNew`, `ExecutionTimeLimit`, política de batería, `Hidden`, ruta del ejecutable y argumentos) + cmd `dumpbin /headers spacewise-cli.exe` muestra el subsistema `Windows GUI` + review de que `crates/scheduler` no depende de `tauri` + test de integración que registra una tarea real en una carpeta de prueba `\Spacewise-test-<uuid>\` con una cuenta estándar, lee su definición y la borra al terminar + review de que ningún camino invoca `schtasks.exe`

- **REQ-068** — Una tarea programada es segura sin nadie delante: su modo por defecto es «solo escanear y
  avisar»; en modo «limpiar» solo ejecuta reglas `seguro` que el usuario eligió al crear la tarea (nunca
  `revisar` ni `peligroso`; sin reglas elegidas, la tarea cubre todas las reglas preseleccionadas, seguras y
  ejecutables, las mismas que usa `build_items` en `crates/cli/src/plan.rs`; una tarea «limpiar» sin reglas
  no limpia nada si no hay ninguna que cumpla eso): las de `delete`/`recycle` siempre a la Papelera (el borrado definitivo nunca va
  desatendido y el CLI lo rechaza) y las `command` solo si su herramienta queda «verificada» en esa ejecución
  (REQ-076; «versión desconocida» y «no confiable» se saltan con aviso). Usa la misma revalidación de rutas
  protegidas y el mismo registro de operaciones. Freno relativo por regla, sin tope fijo de GB: cada regla se
  compara con la mediana de lo que movió o liberó en sus últimas N ejecuciones (N = 5 por defecto), guardada en
  `%LOCALAPPDATA%\Spacewise\scheduled\history.json`; si va a mover más de 3 veces esa mediana **y** más de 1 GB,
  esa regla se salta y se avisa, y las demás se limpian. En la primera ejecución la referencia es el tamaño que
  mostró la vista previa al crear la tarea. El factor, el mínimo absoluto y N se pueden configurar por tarea, y el
  freno se puede desactivar.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"; derived: decisiones del usuario del 2026-12-02 (ronda 1b): freno relativo por regla en vez de tope fijo y comandos verificados permitidos en desatendido
  - Verify: test del CLI en sandbox: tarea nueva sin modo explícito → solo escanea y avisa, árbol intacto; tarea con una regla `revisar` → rechazada al validar; orden de borrado definitivo → `Rejected`; con historial de medianas 200 MB, una regla que va a mover 1,5 GB se salta con aviso y otra normal se limpia; una caché con mediana 10 MB que va a mover 200 MB (más de 3 veces pero menos de 1 GB) se limpia; primera ejecución comparada con la vista previa guardada; freno desactivado → nada se salta por tamaño; regla `command` con herramienta «versión desconocida» → saltada con aviso, y con herramienta verificada (doble del verificador) → ejecutada; ruta protegida dentro de una regla → saltada y registrada

- **REQ-069** — Al terminar cada ejecución, el CLI muestra una notificación toast de Windows con el resumen
  (espacio encontrado o movido a la Papelera, elementos saltados, avisos) y guarda el resultado en
  `%LOCALAPPDATA%\Spacewise\scheduled\` (rotado como REQ-060); la app lo muestra al abrirse. El toast usa el
  AppUserModelID que registra el acceso directo del instalador.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"
  - Verify: test del CLI: tras una ejecución en sandbox existe el fichero de resultado con resumen, avisos y referencia al registro, y el notificador (trait con doble) recibe el resumen + test de componente: la app muestra el último resultado al abrirse + manual: el toast aparece en la máquina del usuario

- **REQ-070** — La acción de la tarea apunta a la ruta absoluta del `spacewise-cli.exe` instalado en la carpeta
  por usuario sin escritura para otros (REQ-059), firmado como el resto (REQ-044). Tras cada actualización y al
  abrirse, la app revalida la ruta de cada tarea suya y la corrige si cambió; el CLI aplica la misma política de
  búsqueda de DLL que la app.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"
  - Verify: test con el doble de `TaskScheduler`: una tarea con una ruta antigua del CLI se corrige al arrancar la app; una tarea ajena a `\Spacewise\<SID>\` o de otro usuario no se toca; un error en una tarea no corta las demás; la ruta del CLI sale de `InstallLocation` de `HKCU`, nunca de la carpeta del proceso en marcha + cmd `signtool verify /pa` y `dumpbin /headers` sobre `spacewise-cli.exe` (REQ-044, REQ-059)

- **REQ-071** — Desde Ajustes el usuario crea, edita, ve y borra sus tareas programadas: frecuencia y hora, modo
  («solo escanear y avisar» por defecto, o «limpiar»), las reglas `seguro` elegibles (sin reglas elegidas, la tarea
  cubre todas las preseleccionadas, seguras y ejecutables; REQ-068), el freno relativo (factor,
  mínimo absoluto, N, o desactivado; REQ-068), y la última ejecución con su resultado y las reglas frenadas.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"
  - Verify: test de componente de Ajustes de programación con el cliente simulado: crear con valores por defecto deja el modo «solo escanear y avisar»; la lista de reglas solo ofrece reglas `seguro` (las `command` con su estado de verificación); el freno viene activado con 3x y 1 GB y se puede cambiar o desactivar; borrar pide confirmación y llama al comando IPC

- **REQ-072** — Ni la app ni el CLI quedan residentes: no hay entrada de inicio automático (`Run`, carpeta Inicio),
  servicio ni proceso en segundo plano; entre ejecuciones programadas no corre nada de Spacewise. El
  desinstalador borra las tareas de `\Spacewise\<SID>\`, esa carpeta y `\Spacewise\` si queda vacía con `spacewise-cli tasks remove-all`
  (que solo toca esa carpeta); en modo actualización no las borra. Antes de copiar ficheros, el instalador (y la
  actualización) espera a que termine un `spacewise-cli` en curso, como mucho 60 s, y si sigue lo termina y lo
  registra. Para poder detectarlo, `spacewise-cli` toma durante toda su vida un segundo mutex con nombre,
  `LocalSpacewise-<SID del usuario>-cli-running` (distinto del de limpieza de REQ-078, que solo se retiene mientras
  limpia), salvo el subcomando `wait-idle`. La espera y la terminación las hace el propio binario firmado, sin
  plugins de NSIS de terceros: el gancho de NSIS (y el desinstalador, antes de `tasks remove-all`) ejecuta con
  `ExecWait` el `spacewise-cli.exe` ya instalado con `wait-idle --timeout 60 --kill-on-timeout`; ese subcomando sondea
  `cli-running` (sin tomarlo) y, si sigue ocupado al vencer el plazo, termina solo los procesos cuya imagen
  (`QueryFullProcessImageNameW`) es exactamente la ruta de ese `spacewise-cli.exe` (nunca por nombre, nunca a sí
  mismo), lo escribe en su salida y devuelve un código: 0 libre, 3 terminado a la fuerza, 4 no se pudo liberar; el
  gancho registra el código en el log del instalador y, si es 4, aborta la instalación con un mensaje.
  - Request: "ese mismo motor es el que debería correr con las tareas programadas, no debería ser necesario tener la app corriendo con el inicio automático en windows para que eso funcione"; derived: el desinstalador no puede usar la app Tauri, una actualización no debe borrar las tareas y no puede sobrescribir un CLI en ejecución (plan-review-2, hallazgo 7)
  - Verify: review del código y del instalador (sin escrituras en `...\CurrentVersion\Run`, sin servicio, sin acceso directo en Inicio) + test de `spacewise-cli tasks remove-all` con el doble de `TaskScheduler`: borra solo las tareas de `\Spacewise\<SID>\`, esa carpeta y `\Spacewise\` si queda vacía; un fallo queda en `failed` y sale con código 1 + test del gancho NSIS en modo actualización (instalación silenciosa con `/UPDATE` sobre una instalación de prueba con una tarea registrada en una carpeta de prueba): la tarea sigue + test de `wait-idle` con un doble que retiene `cli-running`: se libera antes del plazo → código 0 sin terminarlo; no se libera → a los 60 s (plazo de prueba reducido) lo termina y devuelve 3; un proceso con otro nombre de imagen en otra ruta nunca se termina; el propio `wait-idle` no toma `cli-running` + test de que un `spacewise-cli` en marcha retiene `cli-running` y lo suelta al salir (también si muere) + manual: con una tarea programada creada y la app cerrada no hay procesos de Spacewise en el Administrador de tareas; tras desinstalar, la carpeta `\Spacewise\<SID>\` del Programador de tareas no existe

- **REQ-078** — Una sola limpieza a la vez por usuario: la limpieza manual de la app y la de `spacewise-cli`
  toman el mismo mutex con nombre (`Local\Spacewise-<SID del usuario>-cleanup`) antes de leer o escribir
  `scheduled\history.json`, el registro de operaciones o sus ficheros rotados, y lo sueltan al terminar. Si el
  mutex está ocupado, una ejecución programada no limpia, registra «saltada: otra limpieza en curso» y avisa; la
  app no deja confirmar la limpieza y muestra que hay otra en curso. Un mutex abandonado (proceso muerto) se toma
  y se registra. La rotación del registro solo ocurre con el mutex tomado.
  - Request: derived: la limpieza manual y la programada pueden solaparse y corromper `history.json`, el registro de operaciones y su rotación (plan-review-2, hallazgo 8)
  - Verify: test con dos procesos de prueba (el CLI en sandbox y un doble que retiene el mutex): la ejecución programada se salta con el motivo y no toca el árbol ni `history.json`; mutex abandonado → se toma y se registra + test de rotación concurrente: dos escritores que se turnan con el mutex dejan un registro con todas las líneas válidas y como mucho 5 ficheros + test de componente: con el mutex ocupado (cliente simulado) el botón de confirmar está desactivado con el aviso

### Verificación de las herramientas externas (idea del usuario del 2026-12-02)

Cita del usuario: «se podría chequear que el .cmd es el correcto con alguna verificación del sha o la firma».

- **REQ-073** — Antes de lanzar un `.exe` externo (`dotnet`, `uv`, `cargo-cache`, `node`, `python`, y `docker`
  o `cargo` si una regla futura los usa), el ejecutor resuelve su ruta final con `GetFinalPathNameByHandleW`
  sobre un handle abierto sin compartir escritura (así un enlace o junction del `PATH`, como el de nvm4w, se
  verifica y se lanza por su destino real, y el fichero no cambia entre la verificación y el lanzamiento),
  verifica su firma Authenticode con `WinVerifyTrust`
  (revocación desde la caché local, sin forzar red) y exige el publisher esperado para esa herramienta en la lista
  compilada (por ejemplo `Microsoft Corporation` para `dotnet`, `OpenJS Foundation` para `node`, `Python Software
  Foundation` para `python`). Si el `.exe` no está firmado, se compara su SHA-256 con la tabla de hashes conocidos
  por versión (REQ-075). Una firma válida con el publisher esperado cuya revocación no se puede comprobar con la
  caché local (`CERT_E_REVOCATION_FAILURE`, `CRYPT_E_REVOCATION_OFFLINE`, `CRYPT_E_NO_REVOCATION_CHECK`) queda en
  «versión desconocida» con el motivo «revocación no comprobable», nunca en «verificada» ni en «no confiable»
  (REQ-076). Un `.exe` compilado en local (por ejemplo `cargo-cache` instalado con `cargo install`) no tiene firma
  ni un hash publicable, así que siempre queda en «versión desconocida»; la guía lo explica.
  - Request: "se podría chequear que el .cmd es el correcto con alguna verificación del sha o la firma"; derived: decisión de la sesión principal del 2026-12-02 sobre la revocación no comprobable en modo solo caché (plan-review-2, hallazgo 10); derived: `node.exe` puede llegar por un enlace de nvm4w (plan-review-2, hallazgo 4)
  - Verify: test con un `.exe` firmado de prueba (certificado de test de T35 o fixture) y publisher esperado → «verificada»; mismo `.exe` con un byte cambiado → «no confiable»; publisher distinto → «no confiable»; `.exe` sin firmar con hash de la tabla → «verificada» y con hash de otra versión conocida → «no confiable»; doble de `WinVerifyTrust` que devuelve `CRYPT_E_REVOCATION_OFFLINE` con el publisher esperado → «versión desconocida» con motivo «revocación no comprobable» (en manual se pregunta mostrando el motivo; en desatendido se salta) + test con `node.exe` alcanzado por un junction del `PATH` (como `C:\nvm4w\nodejs`): se verifica y se lanza la ruta final, no la del enlace

- **REQ-074** — Las herramientas JS (`npm`, `pnpm`, `yarn`) nunca se lanzan por su `.cmd`: el ejecutor lanza
  `node.exe` (verificado por REQ-073 con publisher `OpenJS Foundation`) con la ruta absoluta del JS de entrada del
  paquete (por ejemplo `node_modules\npm\bin\npm-cli.js`), resuelto desde la instalación (la carpeta final de
  `node.exe` o la carpeta global de npm del `PATH`) sin leer ni interpretar el contenido del `.cmd`. Así `cmd.exe`
  sale de la cadena y desaparece el riesgo de BatBadBut (CVE-2024-24576). La verificación cubre el paquete
  COMPLETO, no solo el JS de entrada: la tabla guarda, para cada versión, la lista ordenada de rutas relativas del
  paquete con el SHA-256 de cada fichero (sacada del tarball oficial); el verificador recorre la carpeta del
  paquete sin seguir reparse points (un reparse point dentro del paquete es «no confiable»), lee la versión de su
  `package.json` y exige la misma lista: un fichero que sobra, que falta o cuyo hash no cuadra hace la herramienta
  «no confiable»; una versión fuera de la tabla, «versión desconocida». Si `pnpm` o `yarn` son shims de corepack
  (la carpeta de `node.exe` tiene `node_modules\corepack` y no el paquete real), el ejecutor no lanza corepack:
  busca el paquete real en la caché de corepack por defecto (`%LOCALAPPDATA%\node\corepack\v1\<herramienta>\<versión>\`,
  con la versión de `lastKnownGood.json` leído con límite de tamaño), lo verifica con la misma tabla de paquete
  completo y lanza `node.exe` con su JS de entrada; si el paquete no está en la caché o su versión no está en la
  tabla, «versión desconocida». Un `pnpm` instalado como `.exe` autónomo se trata según REQ-073. `pip` se verifica
  igual: la carpeta `site-packages\pip\` entera contra la lista del wheel oficial (los `__pycache__` se excluyen
  porque nunca se leen, REQ-077), con la versión de su `pip-<versión>.dist-info`.
  Lista cerrada de ficheros extra permitidos según el origen del paquete: solo para los paquetes de la caché de
  corepack, un fichero `.corepack` en la raíz del paquete, regular y de como mucho 4 KiB (no entra en la lista de
  hashes); ningún otro fichero extra se admite en ningún origen, y el `npm` que viene en el zip oficial de Node se
  verifica sin extras. Dónde se instala la herramienta importa: si la carpeta final de la herramienta admite
  escritura del usuario actual (`GetEffectiveRightsFromAcl`/`AccessCheck` con el token del usuario, incluidos
  los permisos heredados), la herramienta queda en «versión desconocida» con ese motivo (para `pip`, `dotnet` y
  `python.exe` rige además REQ-077, que cubre `Lib` y `sdk`). Para evitar TOCTOU, el verificador abre cada
  fichero del paquete JS (el de entrada y el resto de la lista) con `FILE_SHARE_READ` solamente (sin
  `FILE_SHARE_WRITE` ni `FILE_SHARE_DELETE`) y mantiene esos handles abiertos hasta que termina el proceso hijo;
  node lee entonces los mismos bytes que se verificaron, y si un fichero no se puede abrir así, «no confiable».
  - Request: "se podría chequear que el .cmd es el correcto con alguna verificación del sha o la firma"; derived: un `lib\*.js` modificado saltaba la verificación del JS de entrada (plan-review-2, hallazgo 1); derived: los shims de corepack y los enlaces de nvm4w (plan-review-2, hallazgo 4); derived: decisión del usuario del 2026-12-02 (plan-review-2, hallazgo 3): `ng` sale de la lista
  - Verify: test con una instalación falsa de npm en un `TempDir` (`node.exe` doble y el paquete `npm` con su lista en una tabla de prueba): el proceso lanzado es `node.exe <ruta absoluta>\npm-cli.js cache clean --force` y nunca `cmd.exe`; `npm-cli.js` modificado → «no confiable»; un `lib\*.js` modificado → «no confiable»; un fichero `.js` añadido al paquete → «no confiable»; un fichero borrado → «no confiable»; un junction dentro del paquete → «no confiable»; versión del `package.json` ausente de la tabla → «versión desconocida» + test de fixture de corepack: shim de `pnpm` con el paquete real en la caché y su lista en la tabla → se lanza `node.exe <caché>\pnpm\<versión>\bin\pnpm.cjs` y nunca el JS de corepack; caché vacía → «versión desconocida»; paquete de la caché con un fichero cambiado → «no confiable» + test de `pip` con un `site-packages\pip\` simulado: fichero añadido → «no confiable»; un `__pycache__` con `.pyc` → se ignora + test de permisos con fixture (carpeta de la herramienta con ACL que da escritura al usuario actual → «versión desconocida» con motivo; con ACL solo lectura para el usuario → sigue el flujo normal; test también para el caso de herencia) + test de lista cerrada: un `.corepack` de 1 KiB en un paquete de la caché de corepack → «verificado» y uno de 5 KiB o en otro origen → «no confiable»; cualquier otro fichero extra → «no confiable»; prueba en CI (`known-tools.yml`/`ci.yml`) que descarga el zip oficial de Node de `versions.json` y verifica su `npm` contra la tabla sin falsos «no confiable» + test de TOCTOU: con el paquete falso verificado y el proceso falso vivo, abrir un fichero del paquete para escribir o borrarlo falla con violación de compartición

- **REQ-075** — La tabla de hashes conocidos va incrustada en el binario y guarda, por herramienta y versión, el
  hash de los `.exe` sin firma o la lista ordenada de rutas relativas del paquete completo con el SHA-256 de cada
  fichero (REQ-074); la app no consulta la red para verificar. Las versiones que entran están fijadas en un
  fichero versionado (`scripts/known-tools/versions.json`: herramienta, versión, URL oficial e integridad
  esperada); una versión solo entra en ese fichero si se publicó hace al menos 7 días (fecha del registro npm,
  PyPI o la release oficial), por defecto hasta las 10 últimas de cada rama mantenida. Un script de CI descarga
  los tarballs, wheels y releases oficiales de esas versiones fijadas (nunca «la última»), verifica su integridad
  contra el `sha512` del registro o los checksums publicados por el proyecto y genera la tabla; con la misma
  lista fijada, la tabla sale idéntica byte a byte. El PR con el cambio de la lista y de la tabla nunca se fusiona
  solo (sin auto-merge; lo revisa y fusiona una persona). La release no amplía la lista: regenera la tabla desde
  la lista fijada del commit y falla si no es idéntica a la versionada.
  - Request: "se podría chequear que el .cmd es el correcto con alguna verificación del sha o la firma"; derived: la tabla no era determinista y se podía envenenar con una versión recién publicada (plan-review-2, hallazgo 5)
  - Verify: cmd el script sobre un registro simulado local con un tarball cuyo `sha512` no cuadra → falla sin escribir la tabla; con datos válidos → tabla determinista (dos ejecuciones dan el mismo fichero); una versión publicada hace 3 días → no entra en la lista; modo release con una tabla versionada distinta de la regenerada → falla + review de `known-tools.yml` (sin auto-merge) y de que el código de la app no tiene cliente HTTP para esto (REQ-048) + test de que la tabla incrustada se carga y valida al compilar

- **REQ-076** — Cada herramienta queda en uno de tres estados: «verificada» (firma con el publisher esperado y
  revocación comprobada, o hashes que cuadran con su versión), «versión desconocida» (sin firma válida esperada y
  versión fuera de la tabla, o firma válida con revocación no comprobable, REQ-073) o «no confiable» (firma
  inválida, publisher distinto, o versión conocida con un hash o una lista de ficheros que no cuadra). En modo
  manual, «versión desconocida» pide confirmación mostrando la ruta, el SHA-256 y el motivo, y la decisión se
  guarda solo para ese hash; en modo desatendido se salta con aviso. La confirmación llega por un comando IPC
  propio, `confirm_unknown_tool(plan_id, tool_id)`, que solo lleva esos dos ids: el backend toma la ruta y el hash
  del plan guardado y nunca de la UI, y abre un diálogo nativo de Windows (`TaskDialogIndirect`, «Cancelar» por
  defecto) con la ruta, el SHA-256 y el motivo; la decisión solo se guarda si el usuario acepta en ese diálogo,
  que el código de la interfaz no puede pulsar. «No confiable» nunca se ejecuta y se avisa en los dos modos. El estado, el
  motivo y el hash quedan en el registro de operaciones.
  - Request: "se podría chequear que el .cmd es el correcto con alguna verificación del sha o la firma"; derived: decisión de la sesión principal del 2026-12-02 (plan-review-2, hallazgo 10); derived: faltaba el comando IPC de confirmación y no debe llevar rutas ni hashes (plan-review-2, hallazgo 9); derived: decisión del usuario del 2026-12-02: la confirmación que protege va en un diálogo nativo de Windows que la UI no puede pulsar (modelo de amenazas, F1-6)
  - Verify: test del ejecutor con un doble del verificador para los tres estados en modo manual y desatendido: «verificada» se lanza; «versión desconocida» (por versión fuera de la tabla y por revocación no comprobable) pide confirmación en manual (con ruta, hash y motivo) y se salta en desatendido; «no confiable» nunca se lanza; la línea del registro trae estado, motivo y hash + test del comando IPC `confirm_unknown_tool` con un `plan_id` o un `tool_id` ajenos → `Rejected`, y con ids válidos guarda la aprobación con el hash del plan + review de que el tipo del comando no tiene campos de ruta ni de hash + test de componente de la vista previa con los tres estados + test del backend con un doble del diálogo nativo: `confirm_unknown_tool` con el doble devolviendo «Cancelar» → la decisión no se guarda y la herramienta no se lanza

- **REQ-077** — El proceso de una herramienta externa no hereda el entorno, la carpeta de trabajo ni la
  configuración de proyecto del proceso que lo lanza. El entorno se construye desde cero con una lista blanca por
  herramienta: `SystemRoot`, `SystemDrive`, `windir`, `PATH` filtrado (solo la carpeta final de la herramienta y
  `%SystemRoot%\System32`), `LOCALAPPDATA`, `APPDATA`, `USERPROFILE`, `HOMEDRIVE`, `HOMEPATH`, `TEMP` y `TMP`, más
  valores fijos compilados que desactivan cambios de versión (`YARN_IGNORE_PATH=1`,
  `npm_config_manage_package_manager_versions=false`); corepack nunca se lanza (REQ-074); nunca entran `NODE_OPTIONS`,
  `NODE_PATH`, `npm_config_*` heredadas, `DOTNET_*` (incluida `DOTNET_STARTUP_HOOKS`), `COREPACK_*` heredadas,
  `PYTHON*` ni ninguna otra variable del padre. La carpeta de trabajo es una carpeta vacía propia
  (`%LOCALAPPDATA%\Spacewise\run\<uuid>\`, creada para cada lanzamiento y borrada al terminar), así que no se lee
  ningún `global.json`, `.yarnrc`/`.yarnrc.yml` (`yarn-path`), `package.json` (`packageManager`) ni `.npmrc` de
  un proyecto; antes de lanzar `dotnet`, el ejecutor comprueba que no hay `global.json` en las carpetas
  antecesoras de la carpeta de trabajo y, si lo hay, salta la regla con el motivo. Para toda herramienta, el
  ejecutor comprueba además en cada carpeta antecesora de la carpeta de trabajo, hasta la raíz de la unidad
  (incluidas `%LOCALAPPDATA%`, `%USERPROFILE%` y `C:`), que no hay `.npmrc`, `package.json` con el campo
  `packageManager`, `pnpm-workspace.yaml`, `.yarnrc` ni `.yarnrc.yml`; si aparece alguno, la herramienta queda en
  «versión desconocida» con el motivo y la ruta. Única excepción: el `.npmrc` de `%USERPROFILE%`, que es la
  configuración de usuario de `npm` que ya se respeta (riesgo residual abajo). `pip` se lanza con `python.exe
  -I -S -B -X pycache_prefix=<carpeta vacía propia>` con un `-c` fijo compilado que añade a `sys.path` solo la ruta
  verificada de `site-packages`, con `sys.path.append` (al final, nunca `insert`, para que un módulo de
  `site-packages` no pueda tapar a uno de la biblioteca estándar) (la pasa el ejecutor en la variable propia `SPACEWISE_PIP_SITE` del entorno
  construido, nunca en el texto del `-c`) y ejecuta `runpy.run_module("pip")`: así no se leen `PYTHONPATH`, el directorio actual, los
  `.pth` ni `sitecustomize` de `site-packages`, ni los `.pyc` de `__pycache__`. La configuración de usuario de cada
  herramienta (`%USERPROFILE%\.npmrc`, `pip.ini`, `NuGet.Config`, `uv.toml`) se respeta, y el modelo de amenazas
  lo anota como riesgo residual: puede mover la caché que la herramienta limpia. La biblioteca estándar de Python
  (`Lib`, `encodings`) y las DLL de `sdk<versión>` de .NET se cargan sin verificar, así que `python.exe`
  y `dotnet.exe` solo se lanzan si ni su carpeta final ni su `Lib` o `sdk` admiten escritura del usuario actual
  (misma comprobación de permisos de REQ-074); si la admiten, «versión desconocida» con el motivo (las
  instalaciones por usuario de Python y .NET quedan así fuera de la ejecución automática).
  - Request: derived: el proceso hijo heredaba el entorno, la carpeta de trabajo y la configuración, con vías de inyección por `NODE_OPTIONS`, `NODE_PATH`, `npm_config_*`, `DOTNET_STARTUP_HOOKS`, `global.json`, `PYTHONPATH`, `sys.path` con `-m pip`, `.yarnrc yarn-path` y `packageManager` (plan-review-2, hallazgo 2)
  - Verify: test con el ejecutable falso de REQ-024 que vuelca su entorno y su carpeta de trabajo, lanzado con cada variable puesta en el proceso padre (`NODE_OPTIONS=--require x.js`, `NODE_PATH`, `npm_config_userconfig`, `DOTNET_STARTUP_HOOKS`, `DOTNET_ROOT`, `COREPACK_HOME`, `PYTHONPATH`, `PYTHONSTARTUP`): un test por variable, ninguna llega al hijo y el `PATH` del hijo es exactamente el filtrado + test de carpeta de trabajo: es la carpeta vacía propia, no la del proceso padre, y desaparece al terminar + test con un `global.json` en una carpeta antecesora simulada de la carpeta de trabajo → `nuget-cache` saltada con motivo + test de la línea de `pip`: `-I -S -B -X pycache_prefix=…` y el `-c` fijo; un `.pth` y un `sitecustomize.py` de prueba en el `site-packages` simulado no se ejecutan (con un `python.exe` real si está en la máquina de CI; si no, se ignora con motivo) + test de orden de `sys.path`: un módulo falso de la biblioteca estándar (p. ej. `json.py` falso) dentro del `site-packages` simulado no se carga (se usa el de la biblioteca estándar) + test de fixture de permisos: `python.exe` y `dotnet.exe` falsos cuya carpeta, `Lib` o `sdk` admite escritura del usuario → «versión desconocida» con motivo; solo lectura → sigue + test de carpetas antecesoras: un `.npmrc`, un `package.json` con `packageManager`, un `pnpm-workspace.yaml`, un `.yarnrc` y un `.yarnrc.yml` en una antecesora simulada (uno por test) → «versión desconocida» con motivo y ruta; el `.npmrc` del `%USERPROFILE%` simulado no bloquea

## Acceptance scenarios

### Scenario: primer escaneo y limpieza segura de C:

- **Given** la app instalada por usuario en la máquina de referencia, sin elevación
- **When** el usuario abre la app, escanea C:, revisa las recomendaciones, deja solo las `seguro` preseleccionadas,
  ejecuta un dry-run y luego confirma la limpieza
- **Then** el escaneo termina dentro de los tiempos de REQ-040, `uv\cache` aparece con su tamaño exclusivo
  (≤ ~31 GiB, no 154,6), el dry-run no cambia nada, la limpieza manda los elementos a la Papelera, la UI muestra
  «movido a la Papelera» separado de «liberado», y el registro de operaciones tiene una línea por elemento

### Scenario: carpeta candidata sustituida por un junction

- **Given** una vista previa ya abierta con `%LOCALAPPDATA%\npm-cache` como candidato
- **When** antes de confirmar, `npm-cache` se sustituye por un junction hacia una carpeta con documentos
- **Then** la limpieza salta ese elemento, la carpeta de documentos queda intacta y el registro anota el motivo

### Scenario: varios discos

- **Given** un equipo con C:, D: y una memoria USB
- **When** el usuario abre la app
- **Then** la lista muestra C: y D: (C: primero) y la USB marcada como extraíble; las tres se pueden escanear y
  las tres tienen siempre su barra de ocupación; solo el último disco analizado tiene desglose por categorías
  (el anterior dice «Se descartó al analizar X:. Vuelve a analizarlo»); C: y D: tienen recomendaciones con
  acciones de limpieza y la USB solo informativas, sin botón de limpiar (REQ-001, REQ-022, REQ-080)

### Scenario: archivos de nube

- **Given** OneDrive con archivos «solo en línea»
- **When** se escanea C:
- **Then** esos archivos cuentan 0 bytes locales, se marcan «solo en la nube» y OneDrive no descarga nada

## Edge cases and failure behavior

- Acceso denegado en una carpeta: nodo «sin acceso», el escaneo sigue (REQ-004).
- Ruta de más de 260 caracteres: se usa el prefijo `\\?\`; no se trunca ni se salta en silencio.
- Bucle de reparse points o más de 63 en una ruta: imposible porque no se siguen (REQ-003).
- Archivo bloqueado o en uso al limpiar: se salta, se registra como `InUse` y la limpieza sigue con el resto.
- Fallo de la papelera: no hay borrado definitivo de respaldo (REQ-028); el borrado definitivo solo se hace cuando
  el usuario lo eligió y confirmó dos veces para una regla que lo permite (REQ-050).
- Sin red o GitHub caído al comprobar actualizaciones: se ignora en silencio y se reintenta en el próximo
  arranque (REQ-052).
- Una ruta detectada para `{Projects}` o `{SteamLibrary}` que ya no existe: la regla queda desactivada con el
  motivo y se puede corregir en Ajustes (REQ-020).
- Comando externo que falla o supera el tiempo máximo: se mata el proceso, se registra el código de salida y la
  salida de error, y la regla queda como fallida sin afectar a las demás.
- Unidad desconectada durante el escaneo: el escaneo de esa unidad termina con error visible y las demás siguen.
- Cancelación a mitad de limpieza: termina el elemento en curso, no empieza otro y el registro refleja lo hecho.
- Disco sin NTFS (FAT32, exFAT, ReFS) — decisión del usuario del 2026-12-03: se ve en la lista de discos con el
  aviso «Formato no compatible (<formato>)», sin botón de escanear, y `start_scan` lo rechaza con `Rejected`: solo
  se escanean unidades NTFS (si el formato no se puede leer, no se bloquea).
- Dos instancias de la app: la segunda trae al frente la primera (instancia única), para no limpiar en paralelo.

## Non-functional requirements

- Seguridad: REQ-026 a REQ-036, REQ-044 a REQ-047, REQ-050, la seguridad de toda la app en REQ-055 a REQ-065, la del modo desatendido en REQ-067,
  REQ-068, REQ-070, REQ-072 y REQ-078, y la verificación y el aislamiento de herramientas externas en REQ-073 a
  REQ-077; la versión portable en REQ-079.
- Privacidad: REQ-048, REQ-049, REQ-052 y REQ-079; el registro de operaciones contiene rutas y nunca sale del equipo.
- Accesibilidad: REQ-017.
- Diseño: REQ-054 (dirección visual aprobada y revisión de diseño sin hallazgos materiales).
- Rendimiento: REQ-040 a REQ-043 (SSD; en disco giratorio solo se exige progreso visible y REQ-006). Los dos
  discos de la máquina de referencia (C: y D:) son SSD NVMe (verificado el 2026-12-02), así que las cifras valen
  tal cual.
- Compatibilidad: REQ-053; Windows 10 22H2 y Windows 11 de 64 bits con WebView2 (incluido en Windows 11; el
  instalador lo instala por usuario si falta).
- Operabilidad: log de diagnóstico local rotado (máximo 10 MB) en `%LOCALAPPDATA%\Spacewise\logs\`.

## Non-goals

Fuera de alcance de este cambio (ver `research.md`, «Decisiones de alcance»):

- **Fase 2**: ayudante elevado separado; escaneo por MFT y rescaneo incremental por USN; ejecutar las 16 reglas
  con `requires_admin`.
- **Fase 3 o posterior**: duplicados por hash; deshidratar archivos de OneDrive; historial y crecimiento entre
  escaneos; exclusiones con patrones definidas por el usuario; limpieza en unidades extraíbles o USB (en el MVP
  solo se escanean y se visualizan, REQ-001); unidades de red; firma de producción
  efectiva (REQ-045 queda preparado); tareas programadas y autoactualización en la versión portable (REQ-079
  solo avisa). La limpieza programada ya no está aquí: entra en el MVP con REQ-066 a
  REQ-072 (petición del usuario del 2026-12-02), sin proceso residente, servicio ni inicio automático de la app.
- **Nunca**: limpieza del registro de Windows; borrado manual de WinSxS o de cualquier ruta protegida;
  telemetría o analítica; borrado seguro/triturado; desinstalador de programas; macOS y Linux; distribución por
  Microsoft Store; ejecución de reglas descargadas de internet; borrado definitivo fuera de las reglas `seguro` +
  `regenerates` (REQ-050); instalar actualizaciones sin preguntar.

## Open questions

Todas resueltas por el usuario el 2026-12-02; no quedan preguntas abiertas que cambien la especificación.

- **D1 — Zonas protegidas**: se miden y se muestran en los gráficos con un candado, pero nunca ofrecen acciones
  (REQ-018, REQ-030).
- **D2 — Borrado definitivo**: se ofrece con doble confirmación solo en las reglas con `risk` = `seguro` y
  `regenerates` = `true`; todo lo demás va siempre a la Papelera, y vaciarla es un paso aparte (REQ-028, REQ-029,
  REQ-050).
- **D3 — Licencia y distribución**: código abierto, licencia MIT, repo público de GitHub; las actualizaciones
  salen de GitHub Releases (REQ-046, REQ-051).
- **D4 — Actualizaciones**: comprobación al arrancar, preguntando antes de instalar, que se puede apagar; es la
  única conexión de red de la app (REQ-048, REQ-052).
- **D5 — Valores por defecto decididos por la sesión principal**: las rutas de `{Projects}`, `{SteamLibrary}` y
  similares se detectan solas y se pueden configurar (REQ-020); sistema mínimo Windows 10 22H2 o Windows 11 de
  64 bits (REQ-053); instalador NSIS por usuario (REQ-044); la firma de producción con Azure Artifact Signing
  queda pendiente de que el usuario decida pagarla (REQ-045). C: y D: son SSD NVMe (verificado), así que las
  cifras de rendimiento valen (REQ-040 a REQ-043).
- **D6 — Diseño**: moderno, vistoso, con muy buena UI/UX y sin el aspecto genérico de «hecho por IA»; la
  dirección visual la aprueba el usuario antes de implementar la UI (REQ-054).
- **D7 — Versión portable**: «portable sin tareas»: zip firmado con los dos `.exe`, sin tareas programadas,
  actualizaciones solo como aviso con enlace, datos en `%LOCALAPPDATA%` salvo que exista el fichero `portable`
  junto al `.exe` (REQ-079).

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

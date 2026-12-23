# Modelo de amenazas de Spacewise

> Versión en inglés: [threat-model.en.md](threat-model.en.md). Las dos versiones dicen lo mismo; si no
> coinciden, manda esta.

- **Estado**: borrador escrito en la Fase 0 (tarea T4), antes del puente IPC (T20). Se revisa en los
  checkpoints de seguridad T19 y T23 y en la revisión final T38. Actualizado con la ronda 4 de revisión del plan
  (versión portable, 2026-12-02).
- **Requisito principal**: REQ-055. También fija la decisión sobre `isolation` de REQ-057.
- **Fuentes**: `.sdd/changes/spacewise-mvp/spec.md` (REQ-001 a REQ-079), `plan.md` (T1 a T42) y
  `plan-review-2.md` (hallazgo 2, vías de inyección del proceso hijo).
- **Método**: STRIDE por frontera de confianza. Cada amenaza lleva su mitigación, el requisito que la exige y
  la tarea que la implementa o la prueba. Las rutas usan `%USERPROFILE%`, `%LOCALAPPDATA%` o `<user>`, nunca
  nombres reales.

Leyenda STRIDE: **S** suplantación, **T** manipulación, **R** repudio, **I** revelación de información,
**D** denegación de servicio, **E** elevación de privilegios (o de capacidad: hacer algo que el usuario no
pidió).

## 1. Qué es Spacewise, en una línea

Analizador y limpiador de disco para Windows 10 22H2+ y 11 x64, sin admin (`asInvoker`, REQ-036): una app Tauri
2 (WebView2 + React) y un CLI headless (`spacewise-cli`) que comparten el motor en Rust (`scanner`, `rules`,
`cleaner`). Se distribuye como instalador NSIS por usuario y como zip portable (REQ-079). Sus conexiones de
red son la comprobación de actualizaciones en GitHub Releases (REQ-048) y, con permiso, los informes de error (sección 13).

## 2. Activos

| Id | Activo | Por qué importa |
|----|--------|-----------------|
| AC1 | Archivos del usuario en sus discos | Lo que más se puede dañar: un borrado equivocado es irreversible o, en la Papelera, fácil de perder. |
| AC2 | Rutas y nombres de archivo (árbol escaneado, vista previa) | Son datos personales (REQ-048, REQ-049). |
| AC3 | Registro de operaciones (`operations\`), resultados de tareas (`scheduled\`), ajustes, log | Prueban qué se borró y cuándo; contienen rutas (REQ-034, REQ-060). |
| AC4 | Clave privada del updater | Quien la tenga puede firmar una actualización que la app aceptará (REQ-046, REQ-058). |
| AC5 | Binarios instalados o portables (`Spacewise.exe`, `spacewise-cli.exe`) y su carpeta | Si se cambian, se ejecuta código ajeno con la cuenta del usuario, también desde la tarea programada (REQ-059, REQ-070). |
| AC6 | Tareas programadas de la carpeta `\Spacewise\` y su fichero de definición | Una tarea manipulada limpiaría sin nadie delante (REQ-067, REQ-068). |
| AC7 | Tabla incrustada de hashes conocidos y lista compilada de publishers | Decide qué herramienta externa se considera «verificada» (REQ-073, REQ-075). |
| AC8 | Seed de reglas y lista de rutas protegidas, incrustados en el binario | Deciden qué se puede borrar y qué nunca (REQ-019, REQ-030). |
| AC9 | Secretos de CI y del repo (firma de producción futura, `GITHUB_TOKEN`) | Permiten publicar una release maliciosa (REQ-045, REQ-063). |
| AC10 | Carpeta de datos de WebView2 (`EBWebView`) | Estado del navegador incrustado; en portable vive en `data\` (REQ-079). |

## 3. Atacantes

| Id | Atacante | Qué puede hacer | Qué no puede hacer |
|----|----------|-----------------|--------------------|
| AT1 | Archivo o carpeta con nombre malicioso | Llegar al disco por una descarga, un zip, un repo clonado o un USB, y hacer que la app muestre o procese ese nombre (HTML, plantillas, caracteres bidi, rutas larguísimas, nombres reservados, ADS). | Ejecutar código por sí mismo. |
| AT2 | Otro proceso local sin admin | Otra cuenta estándar del equipo, o un proceso de integridad baja o en AppContainer de la misma sesión. Puede escribir en carpetas compartidas (`C:\` raíz si lo permite su ACL, `C:\ProgramData`, `C:\Users\Public`, carpetas de un USB) y crear objetos con nombre. | Escribir en `%USERPROFILE%` ni en `%LOCALAPPDATA%` del usuario, ni en su `HKCU`. |
| AT3 | Release o dependencia comprometida | Una crate, un paquete npm o una GitHub Action maliciosos; una cuenta de GitHub o un secreto de CI robados; un paquete de herramienta recién publicado y envenenado. | Firmar con la clave del updater si no la robó. |
| AT4 | Red | Interceptar, redirigir o bloquear la comprobación de actualizaciones (Wi-Fi pública, DNS envenenado, proxy). | Romper TLS con certificados válidos de una CA de confianza (fuera de alcance). |
| AT5 | Herramienta externa manipulada o suplantada en el `PATH` | Un `npm.cmd`, `uv.exe` o `node.exe` falsos en una carpeta del `PATH` o en la carpeta de trabajo, un paquete npm/pip retocado, un shim de corepack, un junction de nvm4w hacia otro sitio, variables de entorno o ficheros de configuración que cambian lo que la herramienta ejecuta. | Cambiar ficheros dentro de una carpeta sin permiso de escritura para el usuario. |

**Fuera de alcance** (se dice para no prometer de más):

- Un **administrador** o `SYSTEM`: puede cambiar cualquier binario, el registro y las ACL.
- **Código que ya se ejecuta con la cuenta del usuario** (malware en su sesión con integridad media): puede
  escribir en `%LOCALAPPDATA%`, en la carpeta de instalación por usuario, en `HKCU`, en las tareas del usuario
  y en el propio `spacewise-cli.exe`; ninguna comprobación de la app lo detiene. Spacewise no es un antivirus.
- Acceso físico, kernel, firmware y fallos de Windows o de WebView2 sin parche.

## 4. Alcance honesto de la verificación de herramientas (REQ-073 a REQ-076)

La verificación de herramientas externas (firma Authenticode con el publisher esperado, tabla de hashes del
paquete completo, tres estados y confirmación en manual) **protege de herramientas manipuladas o suplantadas en
el `PATH`** (AT5): un `.exe` falso puesto antes en el `PATH`, un `npm-cli.js` o un `lib\*.js` cambiados, un
paquete con ficheros de más, un shim que apunta a otro sitio, una versión recién publicada y envenenada.
El `npm` que trae el zip oficial de Node no es byte a byte el del registro (saltos de línea CRLF, espacios finales
recortados, carpetas `test` podadas y un `.npmrc` vacío). Por eso la tabla guarda de él una segunda variante,
`npm-node` (hashes sacados del zip oficial, comprobado contra su `SHASUMS256.txt`, solo de las últimas versiones
de las líneas 22, 24 y 26 de Node). El verificador acepta un `npm` si coincide **entero y sin normalizar** con una de las
dos variantes (ficheros presentes, ausentes y hashes); un paquete que mezcla ficheros de las dos no coincide con
ninguna y es «no confiable», igual que un `.js` cambiado. No hay ninguna normalización ni ficheros tolerados.

**No protege de un atacante que ya ejecuta código con la cuenta del usuario**: ese atacante puede cambiar la
configuración de usuario de la herramienta, el fichero de tareas, los ajustes de Spacewise o el propio
`spacewise-cli.exe` de la instalación por usuario. Tampoco verifica todo lo que la herramienta carga: la
biblioteca estándar de Python y las DLL del SDK de .NET no se verifican (ver riesgos residuales). La
verificación reduce el riesgo de lanzar algo distinto de lo que se espera; no lo elimina.

## 5. Fronteras de confianza

| Id | Frontera | Lado no confiable → lado confiable |
|----|----------|------------------------------------|
| F1 | WebView ↔ IPC ↔ motor | Código JS de la UI (que muestra nombres de AT1 y puede venir de una dependencia de AT3) → comandos IPC en Rust → motor. |
| F2 | Updater | Red y GitHub Releases (AT3, AT4) → módulo de actualización en Rust → instalador. |
| F3 | Instalador y desinstalador | Paquete NSIS descargado, carpeta de descarga, `ExecWait` del CLI → carpeta de instalación por usuario. |
| F4 | Sistema de archivos | Árbol del disco, reparse points, archivos de nube, volúmenes (AT1, AT2) → escáner y limpiador. |
| F5 | Proceso hijo (herramientas externas) | `PATH`, entorno, carpeta de trabajo, configuración y ficheros de la herramienta (AT5) → ejecutor de comandos. |
| F6 | Programador de tareas y CLI desatendido | Fichero de definición de tareas, Programador de Windows, mutex con nombre (AT2) → `spacewise-cli`. |
| F7 | Cadena de suministro y CI | Crates, paquetes npm, Actions, registros de herramientas (AT3) → build, tabla de hashes y release. |
| F8 | Datos locales y modo portable | Carpeta de datos (`%LOCALAPPDATA%\Spacewise\` o `data\` junto al `.exe`), ficheros `portable` y ajustes (AT2) → app y CLI. |

F1 a F4 son las que nombra REQ-055; F5 a F8 separan partes que en la especificación cuelgan de esas cuatro,
para que cada amenaza tenga un sitio claro.

## 6. Amenazas STRIDE por frontera

### F1 — WebView ↔ IPC ↔ motor

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F1-1 | E | AT1 | Un nombre como `<img src=x onerror=…>` ejecuta JS en la UI (XSS) y, desde ahí, llama comandos IPC. | Texto siempre escapado (lista, explorador, tooltip, SVG, `title`, `aria-label`); prohibidos `dangerouslySetInnerHTML` e `innerHTML` por lint; CSP sin `unsafe-eval` ni `unsafe-inline` en `script-src`. | REQ-056 | T28, T20, T34 |
| F1-2 | S | AT1 | Caracteres bidi (U+202E, LRI…) o de control hacen que `gpj.exe` parezca `exe.jpg` y el usuario confirme algo que no es. | Los caracteres de control y bidi se muestran neutralizados; la vista previa muestra la ruta absoluta. | REQ-056, REQ-026 | T28, T31, T34 |
| F1-3 | E | AT3 | Una dependencia npm comprometida ejecuta JS en la UI e intenta leer o escribir archivos o abrir procesos. | Capabilities mínimas: solo comandos propios y solo para la ventana principal; sin plugins `fs`, `shell`, `http` ni `opener`. | REQ-057 | T20, T23 |
| F1-4 | T | AT1, AT3 | JS malicioso manda por IPC una ruta, un patrón o un comando para borrar lo que quiera. | Las órdenes de limpieza solo llevan `plan_id` e ids de candidatos; el backend rechaza ids ajenos al plan guardado; ningún tipo IPC tiene campos de ruta (`run_cleanup`, `export_oplog`, `confirm_unknown_tool`). | REQ-026, REQ-034, REQ-076 | T17, T20 |
| F1-5 | E | AT1, AT3 | JS malicioso pide borrado definitivo para una regla que no lo admite. | El motor decide el borrado definitivo con la regla del seed incrustado, nunca con un flag del IPC; solo 13 reglas `seguro` + `regenerates` lo admiten. | REQ-050 | T13, T14, T15 |
| F1-6 | E | AT1, AT3 | JS malicioso salta la doble confirmación del borrado definitivo o aprueba una herramienta en «versión desconocida» sin que el usuario lo vea. | Parcial: el alcance queda limitado a las 13 reglas de F1-5 y a herramientas del plan guardado con su hash. La segunda confirmación del borrado definitivo y la aprobación de la herramienta las muestra Rust en un diálogo nativo de Windows (`TaskDialogIndirect`, «Cancelar» por defecto) que el JS no puede pulsar; sin él no se borra ni se guarda nada (decisión del usuario del 2026-12-02). | REQ-050, REQ-076 | T20, T31 |
| F1-7 | D | AT1, AT3 | Argumentos gigantes (cadena de 1 MB, 10⁶ ids) o un panic en un comando tumban la app. | Validación de tamaño, enum e ids en Rust con error tipado; panics capturados en la frontera IPC. La protección contra panics depende de `panic = "unwind"` en el perfil de release, y los comandos `async` no deben usar `block_on` (riesgo de panic «Cannot start a runtime from within a runtime»; T23 A1 en curso, A5 corrige el comentario de `guard.rs`). | REQ-057, REQ-061 | T20 |
| F1-8 | I | AT1, AT3 | JS malicioso envía rutas (datos personales) a un servidor. | CSP `connect-src ipc: http://ipc.localhost` sin dominios remotos; sin contenido remoto; navegación y `window.open` bloqueados; sin plugin `http`; conexiones propias de WebView2 cortadas con `additionalBrowserArgs`. | REQ-048, REQ-056 | T20, T38 |
| F1-9 | E | AT2 | Otro proceso lanza una segunda instancia con argumentos (`C:\`, `--clean`, `spacewise://…`) para que la primera actúe. | Los argumentos de una segunda instancia solo traen al frente la ventana. | REQ-064 | T21 |
| F1-10 | E | AT3 | Devtools abiertas en release permiten ejecutar JS arbitrario en la UI. | Devtools apagadas en el build de release. | REQ-056 | T20 |
| F1-11 | R | AT1, AT3 | Una limpieza hecha desde la UI no deja rastro de qué se pidió. | Registro de operaciones JSON Lines con regla, ruta, acción y resultado, también en dry-run y para el estado de verificación de herramientas. | REQ-034, REQ-076 | T17, T40 |
| F1-12 | E, T | AT1, AT3 | `delete_local_data` no pasa por un diálogo nativo: un JS comprometido puede borrar el registro de operaciones, las aprobaciones y los ajustes sin que el usuario lo vea. `delete_local_data` también quita las tareas programadas del usuario (salvo en la portable). | Riesgo residual aceptado (§8, punto 13): el daño se limita a datos locales propios. La operación se serializa con el mutex de limpieza (T23 A2, en curso). | REQ-034, REQ-049, REQ-078 | T21 |
| F1-13 | E | AT4, AT3 | Las notas de versión de `latest.json` son texto no confiable y podrían pintarse como HTML (XSS). | La UI las pinta siempre como texto, igual que F1-1 (T28). | REQ-056, REQ-052 | T28 |
| F1-14 | E | AT1, AT3 | JS malicioso usa `open_settings` para abrir otra cosa con el shell (un `.exe`, una URL, un protocolo ajeno) o para lanzar páginas de Configuración a voluntad. | Lista cerrada: el comando solo recibe el id de un candidato del escaneo cargado y el backend lee `settings_uri` de **su regla** en el seed incrustado; el frontend nunca manda la cadena. `settings_uri` se valida al cargar las reglas (`ms-settings:` seguido solo de `[a-z0-9-]`; si no cumple, la regla no carga) y se vuelve a validar justo antes de `ShellExecuteW`, sin plugin `opener`. Candidato inexistente, sin escaneo o sin URI da un error tipado y no se abre nada. Solo hay dos páginas en el seed (`ms-settings:storagesense`, `ms-settings:appsfeatures`), que no ejecutan nada por sí mismas. | REQ-022, REQ-057 | T20, T42 |
| F1-15 | E | AT1, AT3 | JS malicioso usa `open_releases_page` para abrir una URL de su elección en el navegador (phishing, descarga). | El comando no tiene argumentos y abre la constante compilada `RELEASES_PAGE` con `ShellExecuteW`; nunca una URL del frontend ni de `latest.json`. Solo funciona en la versión portable (en la instalada da `Rejected`). | REQ-057, REQ-079 | T42 |
| F1-16 | D | AT1, AT3 | JS malicioso llama a `app_ready` o `splash_painted` para mostrar la ventana antes de tiempo o repetidamente. | El comando no tiene argumentos ni datos; solo muestra la ventana `main` la primera vez (después no hace nada) y la capability lo limita a esa ventana. Ambos comandos comparten el mismo indicador de una sola vez. Un tope de 3 s la muestra igual si el script del splash no avisa. | REQ-057 | T39 |
| F1-17 | E | AT1, AT3 | JS malicioso usa `open_in_explorer` para mostrar en el Explorador una ruta ajena al análisis (una carpeta del usuario, una ruta de red o de dispositivo) o para lanzar algo con el shell. | La UI manda solo el id del análisis y el id del nodo, nunca una ruta: el backend resuelve la ruta desde el árbol del último análisis y la valida otra vez como ruta absoluta de disco (`X:\...`, sin prefijo UNC ni de dispositivo, sin caracteres de control ni los prohibidos en Windows). Usa `SHOpenFolderAndSelectItems` (sin plugin `opener`, sin `cmd.exe`, sin proceso nuevo ni línea de comandos), que solo abre una ventana del Explorador con el elemento seleccionado: no ejecuta, no borra, no lee su contenido. Análisis viejo, sin análisis o nodo inexistente dan un error tipado y no se abre nada. | REQ-057 | T20 |
| F1-18 | E | AT1, AT3 | JS malicioso usa `open_cloud_storage` para abrir una URL de su elección en el navegador. | El comando recibe solo la letra de la unidad. El backend comprueba que es una unidad virtual de nube conocida y abre la página de ese proveedor, una constante compilada de una lista cerrada. Nunca acepta una URL del frontend. | REQ-028 (0.4) | T6 |
| F1-19 | E | AT1, AT3 | JS malicioso usa `open_recycle_bin` para abrir otra carpeta o lanzar un programa. | El comando no tiene argumentos: abre la Papelera de Windows por su nombre fijo del sistema y no borra ni restaura nada. | REQ-025 (0.4) | T5 |
| F1-20 | T | AT1, AT3 | JS malicioso o una lista de recomendaciones renumerada hace que una limpieza actúe sobre carpetas distintas de las confirmadas. | El motor anula los planes al cambiar las exclusiones y exige el análisis vivo. La interfaz ata cada plan a la revisión de la lista con que se hizo y no reintenta con otra. Una regla de administrador solo se acepta con todas sus carpetas. `get_plan_files` recibe plan y elemento, nunca una ruta. | REQ-003, REQ-008, REQ-011 (0.4) | T22 |
| F1-21 | D, T | AT1, AT3 | JS malicioso usa `empty_recycle_bin` para vaciar la Papelera de otro disco o sin permiso. | Recibe solo una letra, que debe ser un volumen local listado. Pide siempre el diálogo nativo, con disco y tamaño; después comprueba el número de serie y que no haya más que lo mostrado. | REQ-012 (0.4) | T2 |
| F1-22 | T, I | AT1, AT3 | JS malicioso usa `start_cloud_scan` para limpiar o descargar archivos de la nube, o `revoke_approved_tool` para dar permisos. | El mapa de la nube no genera candidatos y ninguna limpieza lo acepta como origen; solo lee nombres y tamaños. `revoke_approved_tool` solo quita permisos. | REQ-013, REQ-029 (0.4) | T6, T3 |

### F2 — Updater

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F2-1 | S, T | AT4 | Un atacante en la red sirve un `latest.json` o un paquete falsos. | Solo HTTPS al endpoint fijo. Las redirecciones de la descarga no se filtran por dominio (riesgo aceptado, T23 A3): la garantía de integridad es la firma minisign, no la lista de dominios. Firma del paquete verificada con la clave pública de la configuración antes de instalar; paquete con firma alterada → rechazado. | REQ-046, REQ-058 | T24 |
| F2-2 | T | AT4, AT3 | Downgrade a una versión antigua con fallos conocidos. | Nunca se instala una versión igual o anterior. | REQ-058 | T24 |
| F2-3 | E | AT3 | Robo de la clave privada del updater para firmar una actualización maliciosa. | La clave no está en el repo: secreto cifrado del entorno `release` de GitHub, que solo pueden usar las etiquetas `v*`, y DPAPI en local; Gitleaks en CI. En `release.yml` la clave solo está en el `env` del paso que firma (`tauri signer sign` sobre el instalador y el zip portable ya construidos), nunca en el de `pnpm tauri build`, que ejecuta código de terceros (vite, sus plugins, los `build.rs`); `scripts/check-signing-key.mjs` lo comprueba en `check:scripts`. Riesgo residual si se roban CI y clave a la vez (§8). | REQ-046, REQ-058, REQ-063 | T24, T2 |
| F2-4 | E | AT4 | Se instala una actualización sin que el usuario lo pida. | Siempre pregunta antes de descargar e instalar. | REQ-052 | T24, T32 |
| F2-5 | I | AT4 | La comprobación filtra identificadores del equipo o del usuario. | Sin identificadores ni telemetría; apagada = cero peticiones. | REQ-048, REQ-052 | T24, T39 |
| F2-6 | D | AT4 | La red falla o responde con basura y la app se bloquea o se cuelga parseando. | Fallo de red sin error bloqueante y tiempo máximo de 20 s en la comprobación. El plugin del updater (2.14.1) no deja limitar el tamaño de `latest.json` y lo parsea entero; `evaluate_manifest` (con tope de 256 KiB) es solo el modelo probado, no el camino real. El impacto de un manifiesto enorme es solo de memoria, acotado por el timeout; el manifiesto sale de un endpoint fijo de GitHub. | REQ-052, REQ-062 | T24 |
| F2-7 | S | AT4, AT3 | En la portable, un `latest.json` manipulado hace que el botón abra una URL de phishing. | La URL que se abre es una constante compilada, nunca la de `latest.json`; se abre desde Rust con `ShellExecuteW`, sin plugin `opener`. Cuando la versión trae un paquete portable firmado, la portable lo descarga solo tras la confirmación nativa, comprueba su firma y que nombra esa versión, y solo cambia tres ejecutables de nombre fijo. | REQ-079, REQ-057 | T42 |
| F2-8 | E | AT1, AT3 | La UI llama a la apertura de URL con una ruta o un `file://` para lanzar un programa. | Sin plugin `opener`; `ShellExecuteW` solo recibe la constante; ningún comando IPC lleva una URL. | REQ-057, REQ-079 | T20, T42 |

### F3 — Instalador y desinstalador

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F3-1 | T, E | AT2 | Otro usuario cambia el binario instalado o planta una DLL en la carpeta de instalación. | Instalación por usuario en una carpeta sin escritura para otros usuarios (comprobado con `icacls`). | REQ-059 | T35, T39 |
| F3-2 | E | AT1, AT2 | DLL plantada en el directorio actual o junto al `.exe` (p. ej. en la carpeta de descarga) que el binario carga, también por importaciones estáticas que se resuelven antes de que arranque el código. | `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` y `SetDllDirectoryW("")` al arrancar, también en el CLI; los dos `.exe` enlazados con `/DEPENDENTLOADFLAG:0x800` (importaciones estáticas solo desde System32) y `/DELAYLOAD` para las DLL que no son KnownDLLs; comprobado con `dumpbin /headers` (`DependentLoadFlag 800`) y con un `version.dll` canario junto al `.exe` que no se carga. A fecha de T23 esos flags todavía no están; los cierra la verificación con `dumpbin` en T35. La búsqueda de DLL del propio instalador NSIS queda como riesgo residual (§8). | REQ-059, REQ-070 | T1, T20, T35 |
| F3-3 | S | AT3, AT4 | Un instalador falso se hace pasar por Spacewise. | Firma Authenticode con marca de tiempo; `SHA256SUMS` y SBOM en la release; la release dice si no lleva firma de producción; el certificado de prueba nunca firma nada publicado. | REQ-044, REQ-045, REQ-063 | T35, T36 |
| F3-4 | E | AT2 | El gancho del instalador termina procesos ajenos al esperar al CLI. | `wait-idle` solo termina procesos cuya imagen es exactamente la ruta del `spacewise-cli.exe` instalado, nunca por nombre ni a sí mismo; código 4 aborta. | REQ-072 | T18, T35 |
| F3-5 | T | AT2 | Una actualización sobrescribe un CLI en ejecución y deja la instalación a medias. | Espera de hasta 60 s con el mutex `cli-running` y terminación acotada antes de copiar. | REQ-072 | T18, T35 |
| F3-6 | D | AT2 | El desinstalador borra tareas ajenas o deja las de Spacewise. | `tasks remove-all` solo toca la carpeta `\Spacewise\` y solo las tareas del usuario actual (filtro por `UserId`); un error en una tarea no corta las demás (T23 B4, en curso); en modo actualización no borra tareas. | REQ-072 | T22, T35 |
| F3-7 | E | AT2 | El instalador pide elevación o se instala para todos los usuarios. | NSIS por usuario, `asInvoker`, sin UAC; rechaza Windows anterior a 19045 o de 32 bits. | REQ-036, REQ-053 | T35 |
| F3-8 | T | AT1, AT2 | La app deja rastro persistente (inicio automático, servicio) que otro podría secuestrar. | Sin entrada `Run`, servicio ni proceso residente. | REQ-072 | T22, T35 |

### F4 — Sistema de archivos

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F4-1 | T, E | AT2 | Entre la vista previa y el borrado se cambia una carpeta candidata por un junction hacia otra con archivos (TOCTOU). | Revalidación justo antes de cada elemento con un handle `FILE_FLAG_OPEN_REPARSE_POINT`, ruta final, `(VolumeSerial, FileId)` igual al de la vista previa y mismo volumen; borrado definitivo sobre el mismo handle. | REQ-031 | T14, T15 |
| F4-2 | T | AT1, AT2 | Un junction o symlink dentro de una carpeta candidata lleva el borrado fuera (caso BleachBit). | La limpieza nunca entra en un reparse point: borra el enlace, nunca su destino. | REQ-032 | T14 |
| F4-3 | E | AT1 | Una regla o un nombre llevan a borrar una ruta del sistema o del perfil. | Lista de rutas protegidas compilada y no editable; comparación normalizada (`\\?\`, 8.3, mayúsculas NTFS, puntos y espacios finales); rutas con `:` de ADS rechazadas. | REQ-030, REQ-031 | T10, T14 |
| F4-4 | T | AT1 | Borrar dentro de OneDrive o Google Drive borra la copia en la nube. | Archivos de nube nunca se abren ni se borran; raíces de sincronización protegidas. | REQ-010, REQ-033 | T7, T10, T14 |
| F4-5 | T | AT2 | Un USB o una unidad montada en carpeta cambia lo que se borra. | Se borra en volúmenes de clase «fija» y, solo con reglas de archivos sin admin, en unidades extraíbles NTFS con la Papelera activa: únicamente a la Papelera, tras una confirmación nativa que nombra la unidad y comprobando de nuevo la letra y el serial del volumen (F4-14). En unidades de red, nunca (F4-15). Siempre en el mismo volumen que la raíz de la regla. | REQ-001, REQ-031, REQ-098, REQ-099 | T5, T14 |
| F4-6 | T | AT1 | Windows borra para siempre lo que supera la cuota de la Papelera. | Se cancela con `IFileOperationProgressSink` y queda `NotRecycled`; nunca borrado definitivo silencioso. | REQ-028 | T15 |
| F4-7 | D | AT1, AT2 | Árboles patológicos (1 000 niveles, rutas de más de 32 767 caracteres, bucles de reparse points, millones de entradas) agotan memoria o cuelgan el escaneo. | Profundidad máxima, rutas truncadas marcadas, sin recursión en reparse points, memoria acotada. | REQ-061, REQ-041 | T6, T8, T9 |
| F4-8 | I | AT1 | Carpetas sin permiso hacen que el escaneo falle o mienta. | Se marcan «sin acceso» y el escaneo sigue. | REQ-005 | T6 |
| F4-9 | T | AT1 | Rutas de marcadores en ajustes apuntan fuera de lo esperado. | Resolución y validación de raíces de reglas y marcadores. | REQ-020, REQ-062 | T12, T21 |
| F4-10 | R | AT1, AT2 | Un elemento saltado o borrado no queda registrado. | Cada elemento (saltado, reciclado, borrado, `NotRecycled`) tiene su línea en el registro. | REQ-031, REQ-034 | T14, T17 |
| F4-11 | T | AT1 | Una carpeta candidata se borra con sus descendientes protegidos (`.git`, `.env*`, `secrets`, perfiles) o de nube, o la raíz de una regla (p. ej. `%TEMP%`) se borra entera. | Mitigado (T19 H1-H3): los descendientes protegidos y los de nube nunca se borran con su carpeta, y la raíz de una regla solo se vacía, nunca se elimina. | REQ-028, REQ-030, REQ-033 | T13, T14, T15 |

### F5 — Proceso hijo (herramientas externas)

Esta frontera recoge las vías de inyección del hallazgo 2 de `plan-review-2.md`. Cada vía tiene su fila.

| Id | STRIDE | Atacante | Vía de inyección o amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|----------------------------|------------|-----|-------|
| F5-1 | S | AT5 | `.exe` falso antes en el `PATH`, en una entrada relativa o vacía del `PATH` o en el directorio actual. | Búsqueda propia solo en directorios absolutos del `PATH`; nunca el directorio actual ni el de la app; Authenticode con publisher esperado o hash de la tabla. | REQ-024, REQ-073 | T16, T40 |
| F5-2 | E | AT5 | `.cmd`/`.bat` lanzado por `cmd.exe` con argumentos mal escapados (BatBadBut, CVE-2024-24576). | Nunca se lanza un `.cmd`, `.bat` ni `.ps1`; las herramientas JS se lanzan con `node.exe` y la ruta absoluta del JS de entrada. | REQ-024, REQ-074 | T16 |
| F5-3 | T | AT5 | `npm-cli.js`, un `lib\*.js` o un fichero añadido o borrado en el paquete JS o en `site-packages\pip\`. | Paquete completo contra la lista de rutas y SHA-256 por versión; reparse point dentro del paquete → «no confiable». | REQ-074, REQ-075 | T40, T41 |
| F5-4 | T | AT5 | Cambiar un fichero del paquete JS entre la verificación y la lectura de `node` (TOCTOU). | Handles con solo `FILE_SHARE_READ` abiertos hasta que termina el hijo. Es mitigación, no riesgo residual. | REQ-074 | T40 |
| F5-5 | S | AT5 | Junction del `PATH` (p. ej. el de nvm4w) que apunta a otro `node.exe`, o se cambia el destino tras verificar. | Ruta final con `GetFinalPathNameByHandleW` sobre un handle sin compartir escritura; se verifica y se lanza el destino real. | REQ-073 | T40 |
| F5-6 | S | AT5 | Shim de corepack para `pnpm`/`yarn` que descarga o ejecuta otra versión. | Corepack nunca se lanza; se busca el paquete real en la caché de corepack y se verifica igual; si no está, «versión desconocida». | REQ-074, REQ-077 | T16, T40 |
| F5-7 | E | AT5 | `NODE_OPTIONS=--require x.js` en el entorno heredado. | Entorno construido desde cero con lista blanca; `NODE_OPTIONS` nunca entra; un test por variable. | REQ-077 | T16, T19 |
| F5-8 | E | AT5 | `NODE_PATH` hace que `node` cargue módulos de otra carpeta. | Fuera del entorno del hijo. | REQ-077 | T16, T19 |
| F5-9 | E | AT5 | `npm_config_*` heredadas (`userconfig`, `globalconfig`, `cache`, `prefix`…) cambian lo que hace `npm`. | Ninguna `npm_config_*` heredada; solo los valores fijos compilados. | REQ-077 | T16, T19 |
| F5-10 | E | AT5 | `DOTNET_STARTUP_HOOKS`, `DOTNET_ROOT` u otra `DOTNET_*` cargan código en `dotnet`. | Ninguna `DOTNET_*` entra. | REQ-077 | T16, T19 |
| F5-11 | E | AT5 | `global.json` en la carpeta de trabajo o en una antecesora elige otro SDK. | Carpeta de trabajo vacía propia `%LOCALAPPDATA%\Spacewise\run\<uuid>\`; si hay `global.json` en una antecesora, la regla se salta con motivo. | REQ-077 | T16 |
| F5-12 | E | AT5 | `PYTHONPATH`, `PYTHONSTARTUP` u otra `PYTHON*` cargan código en `python`. | Ninguna `PYTHON*`; `python.exe -I -S -B`. | REQ-077 | T16, T19 |
| F5-13 | E | AT5 | La carpeta de trabajo entra en `sys.path` con `-m pip` y un `pip.py` falso se carga. | `-I` y `-c` fijo compilado con `runpy.run_module("pip")`; carpeta de trabajo vacía propia. | REQ-077 | T16 |
| F5-14 | E | AT5 | `.pth` o `sitecustomize.py` en `site-packages`, o `.pyc` de `__pycache__`. | `-S`, `-B` y `-X pycache_prefix=<carpeta vacía>`; `site-packages` añadido con `sys.path.append` (al final, sin tapar la biblioteca estándar); la ruta va en `SPACEWISE_PIP_SITE`, nunca en el texto del `-c`. | REQ-077 | T16 |
| F5-15 | E | AT5 | `.yarnrc`/`.yarnrc.yml` con `yarn-path` lanza otro JS. | Carpeta de trabajo neutra; `YARN_IGNORE_PATH=1`; para `yarn`, un `.yarnrc`/`.yarnrc.yml` en una antecesora bloquea el lanzamiento y la revisión dice cuál es. Excepción: el `.yarnrc` de `%USERPROFILE%` si cabe en 64 KiB y solo tiene líneas vacías, comentarios y `lastUpdateCheck <número>`, lo que `yarn` escribe por su cuenta. Es una lista cerrada porque `yarn` relee el fichero como YAML si su gramática falla. | REQ-077 | T16 |
| F5-16 | E | AT5 | `packageManager` en un `package.json` con corepack, o `manage-package-manager-versions` de pnpm, cambia de versión. | Corepack nunca se lanza; `npm_config_manage_package_manager_versions=false`; `package.json` con `packageManager` (para `npm`, `pnpm` y `yarn`) o `pnpm-workspace.yaml`, `.pnpmfile.cjs` o `.pnpmfile.mjs` (para `pnpm`, que ejecuta los dos últimos) en una antecesora bloquea el lanzamiento. | REQ-074, REQ-077 | T16, T40 |
| F5-17 | E | AT5 | `.npmrc` de proyecto en una antecesora de la carpeta de trabajo. | Para `npm`, `pnpm` y `yarn`, comprobación de antecesoras hasta la raíz de la unidad: si aparece uno, la herramienta no se lanza. Cada herramienta mira solo los ficheros que ella lee. Excepción explícita: `%USERPROFILE%\.npmrc` (riesgo residual §8). | REQ-077 | T16 |
| F5-18 | E | AT2, AT5 | Python o .NET instalados en una carpeta escribible por el usuario cargan `Lib`/`encodings` o DLL de `sdk` sin verificar. | Solo se lanzan si ni la carpeta final ni `Lib`/`sdk` admiten escritura del usuario actual (`AccessCheck` con herencia); si no, «versión desconocida». | REQ-074, REQ-077 | T16, T40 |
| F5-19 | I, E | AT5 | El hijo hereda handles de la app (ficheros, registro, tuberías) o abre una consola. | Sin handles heredados (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`, `stdin` nulo), `CREATE_NO_WINDOW`, sin shell. | REQ-024 | T16 |
| F5-20 | D | AT5 | La herramienta se cuelga y bloquea la limpieza. | Tiempo máximo con kill. | REQ-024 | T16 |
| F5-21 | T | AT3 | Versión recién publicada y envenenada entra en la tabla de hashes. | Lista fijada en `versions.json`; la propuesta semanal solo añade versiones con al menos 7 días desde la publicación, y en un PR hecho a mano eso lo revisa una persona; integridad contra el `sha512` de npm o el `sha256` de PyPI, GitHub y Node (este, además, con firma GPG); tabla determinista; PR sin auto-merge, con la lista de altas y bajas; la CI y la release regeneran la tabla y la comparan. Una versión solo sale con más de 12 meses y fuera de las 3 últimas de su rama, y un `npm` sale de sus dos variantes o de ninguna. | REQ-075, REQ-063 | T41, T35 |
| F5-22 | S | AT5 | Revocación del certificado no comprobable sin red. | Queda en «versión desconocida» con motivo; en desatendido se salta. | REQ-073, REQ-076 | T40 |
| F5-23 | E | AT5 | Una herramienta en «no confiable» o «versión desconocida» se ejecuta sin nadie delante. | «No confiable» nunca se ejecuta; «versión desconocida» pide confirmación en manual, solo para ese hash, y se salta en desatendido. | REQ-076, REQ-068 | T40, T18, T31 |
| F5-24 | R | AT5 | No queda constancia de qué binario se lanzó. | Estado, motivo y SHA-256 en el registro de operaciones; la vista previa muestra ruta absoluta y línea exacta. | REQ-024, REQ-076 | T16, T40, T31 |
| F5-25 | T | AT5 | Windows quita puntos y espacios finales de cada nombre (y trata `CON`, `NUL`, `COM1`... como dispositivos) cuando la ruta no lleva `\\?\`: se verifica la firma de `...\v22.\node.exe` y `CreateProcessW` lanza `...\v22\node.exe`; o se comprueba `x.` por handle y el shell manda a la Papelera `x`. | Función común `win_names::is_altered_by_windows`: una ruta final con un componente que acaba en `.` o espacio, o con nombre reservado, da `Untrusted` en la verificación de herramientas y `UnsupportedPath` en la Papelera, sin tocar nada. | REQ-073, REQ-028 | T40, T15 |
| F5-27 | T | AT5 | Almacén de pnpm (`X:\.pnpm-store\vN`) preparado por otra cuenta para que pnpm borre fuera de él, con una unión o con un nombre que pnpm no reconoce. | La ruta solo se pasa en `--store-dir` si es `v3`, `v10` o `v11` exactos donde pnpm guarda sus almacenes, y solo al pnpm que lee ese formato. El almacén y `files`, `index` y `links` se abren sin seguir enlaces, se compara su ruta final y se retienen con un fichero dentro hasta que pnpm termina. Riesgo residual en §8. | REQ-012 (0.3.1) | T10 |

### F6 — Programador de tareas y CLI desatendido

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F6-1 | E | AT2 | Una tarea programada con privilegios altos o contraseña guardada. | Tarea del propio usuario, `LeastPrivilege`, `TASK_LOGON_INTERACTIVE_TOKEN`, sin contraseña, carpeta `\Spacewise\`. | REQ-067 | T22 |
| F6-2 | E | AT1 | Inyección en la línea de `schtasks` con texto del usuario. | API COM `ITaskService` (o XML generado con tipos); ningún camino invoca `schtasks.exe`; la acción solo lleva el id de la tarea. | REQ-067 | T22 |
| F6-3 | T | AT1 | El CLI borra rutas pasadas en la línea de comandos. | `clean` solo ejecuta un plan o una definición de tarea; una ruta como argumento → error de uso. | REQ-066 | T18 |
| F6-4 | E | AT1 | Una tarea desatendida borra de más (regla `revisar`, borrado definitivo, crecimiento anómalo). | Por defecto solo escanea y avisa; en «limpiar», solo reglas `seguro` elegidas, siempre a la Papelera, freno relativo por regla y, desde la 0.3.0, solo lo aprobado en la vista previa con el freno de lo aprobado (F6-11). | REQ-068, REQ-105 | T18 |
| F6-5 | T | AT2 | La acción de la tarea apunta a otro `spacewise-cli.exe`. | La ruta del CLI sale de `InstallLocation` de `HKCU` y nunca de `current_exe`; la app la revalida al abrirse y tras actualizar. Un test lanza una copia del CLI fuera de la carpeta de instalación y comprueba que no se registra (en curso, T23 B2). | REQ-070, REQ-079 | T22 |
| F6-10 | E, T | AT2 | `\Spacewise\` es común a todo el equipo: otro usuario puede crear la carpeta antes con permisos hostiles, y un administrador puede reescribir o borrar tareas ajenas. | Una subcarpeta por SID con permisos propios y un filtro por `UserId` en `list`, `correct_cli_paths` y `remove_all` (en curso, T23 B3). | REQ-067, REQ-070, REQ-072 | T22 |
| F6-6 | D | AT2 | Limpieza manual y programada a la vez corrompen `history.json` o el registro. | Mutex `Local\Spacewise-<SID>-cleanup`; rotación solo con el mutex tomado; mutex abandonado se toma y se registra. | REQ-078 | T17, T18 |
| F6-7 | D | AT2 | Otro proceso crea antes el mutex con ese nombre y bloquea las limpiezas. | Parcial: el nombre incluye el SID y vive en el espacio `Local\` de la sesión, así que otra cuenta en otra sesión no lo alcanza; la ejecución se salta con aviso, sin borrar nada. Solo es denegación de servicio. | REQ-078 | T17 |
| F6-8 | T | AT1 | Un fichero de tareas o de ajustes enorme o mal formado. | Límites de tamaño antes de parsear y validación; si falla, valores por defecto con motivo. | REQ-062 | T11, T21 |
| F6-9 | R | AT1 | Una ejecución desatendida no deja constancia. | Resultado en `scheduled\`, toast con resumen, registro de operaciones. | REQ-069, REQ-034 | T18 |

### F7 — Cadena de suministro y CI

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F7-1 | T | AT3 | Paquete npm malicioso ejecuta scripts al instalar. | pnpm endurecido: `ignoreScripts`, `minimumReleaseAge`, `allowBuilds`, `verifyStoreIntegrity`, versiones exactas; Socket ≥ 0,7 por dependencia directa. | REQ-047 | T1, T2 |
| F7-2 | T | AT3 | Crate o paquete con un aviso de seguridad conocido. | `cargo-deny`/`cargo-audit` y `pnpm audit` en CI; fuentes solo crates.io. | REQ-063 | T2 |
| F7-3 | T | AT3 | GitHub Action cambiada en su etiqueta. | Actions fijadas por SHA; script de CI que lo exige. | REQ-063 | T2 |
| F7-4 | E | AT3 | `GITHUB_TOKEN` con permisos de más publica o fusiona código. | `contents: read` por defecto; escritura solo en el job de release y en el de la tabla; el PR de la tabla no se fusiona solo y pasa CI lanzada a mano. | REQ-063, REQ-075 | T2, T41 |
| F7-5 | I | AT3 | Secretos o datos personales en el repo público. | Gitleaks/GitGuardian; check de CI contra `C:\Users\<nombre>`; inventario personal en `docs/private/` ignorado; rutas del entorno, nunca literales. | REQ-051, REQ-058 | T1, T2 |
| F7-6 | R | AT3 | Una release no se puede comprobar contra su código. | Builds reproducibles en CI, `SHA256SUMS`, SBOM CycloneDX, tabla de hashes regenerada y comparada. | REQ-063, REQ-075 | T35 |
| F7-7 | E | AT3 | El certificado de prueba firma un artefacto publicado. | El certificado de prueba nunca entra en CI; sin firma de producción, las notas lo dicen. | REQ-044 | T35 |
| F7-8 | E | AT3 | `unsafe` o `unwrap` en caminos alcanzables con entrada externa abren corrupción de memoria o caídas. | `unsafe` solo en módulos `ffi` con `SAFETY`; `forbid(unsafe_code)` en el resto; clippy con `unwrap_used`/`expect_used`. | REQ-061 | T1, T2, T20 |

### F8 — Datos locales y modo portable

| Id | STRIDE | Atacante | Amenaza | Mitigación | REQ | Tarea |
|----|--------|----------|---------|------------|-----|-------|
| F8-1 | I | AT2 | Otro usuario lee el registro de operaciones o el último escaneo (rutas personales). | Datos solo en `%LOCALAPPDATA%\Spacewise\` (o `data\` portable) con la ACL del perfil, sin ACE para otros; sin secretos ni telemetría. | REQ-060, REQ-049 | T21, T42 |
| F8-2 | D | AT1 | El log o el registro crecen sin límite. | Rotación a 10 MB por fichero, como mucho 5. | REQ-060 | T17, T21 |
| F8-3 | T | AT2 | `data\` de la portable es un junction o un reparse point hacia otra carpeta. | `portable` debe ser fichero regular; `data\` comprobado con `FILE_FLAG_OPEN_REPARSE_POINT`; si es reparse point o no admite escritura → error claro y salida, sin volver en silencio a `%LOCALAPPDATA%`. | REQ-079 | T42 |
| F8-4 | T | AT2 | «Borrar datos locales» sigue un junction dentro de la carpeta de datos y borra otra cosa. | Borrado sin seguir reparse points (test con junction dentro de `data\`). | REQ-079, REQ-049 | T42 |
| F8-5 | T, I | AT2 | La portable se descomprime en una carpeta que otros usuarios pueden escribir (raíz de una unidad, carpeta compartida, USB): `data\` heredaría sus permisos y otros podrían leer o cambiar ajustes y registro; o, peor, renombrar `Spacewise.exe` o `spacewise-cli.exe` (`FILE_DELETE_CHILD`), cambiar `data\` por otra carpeta suya tras la comprobación del arranque o plantar un fichero durante su creación. | Decisión del usuario del 2026-12-03: la portable arranca desde cualquier carpeta y volumen; en un PC personal, si un atacante o un virus ya está dentro, da igual dónde esté el `.exe`, así que ese riesgo se acepta y la DACL de la carpeta del programa no bloquea el arranque. `data\` nace con su DACL protegida (`CreateDirectoryW` con el descriptor, sin hueco entre crear y proteger), y en cada arranque la app le pone una DACL protegida propia (sin herencia; control total solo para el usuario actual y SYSTEM). `data\` con un dueño que no sea el usuario, SYSTEM o Administradores (con el token elevado Windows pone a Administradores como dueño por defecto; por eso `data\` se crea con `O:<usuario>` y se aceptan esos tres) o con una ACE de escritura para otro SID: solo se deja un aviso en el log (mejor esfuerzo) y se intenta protegerlo; sin escritura real (se prueba con un fichero temporal), un reparse point o un fichero → `DataDirUnavailable` con motivo, sin volver a `%LOCALAPPDATA%`. En un volumen sin `FILE_PERSISTENT_ACLS` (FAT32/exFAT) arranca con `data\` sin proteger. Lo que no se acepta es elevar desde ahí: `spacewise-helper.exe` solo se lanza con permisos de administrador si él y su carpeta admiten escritura únicamente del usuario, SYSTEM y Administradores (la misma regla que las tareas programadas); en una carpeta abierta a otras cuentas o en un volumen sin permisos, el análisis y la limpieza como administrador no se ofrecen y la app dice por qué. Así otra cuenta del equipo no puede cambiar el ayudante y esperar a que el usuario acepte el aviso de UAC. Una carpeta que el propio usuario puede escribir cuenta como cerrada: quien ya corre como el usuario no gana nada cambiando el ayudante hasta que el usuario acepte la elevación, y eso solo lo evitaría una instalación para todo el equipo. La actualización portable renueva también el ayudante, y en una carpeta cerrada descarta una `update\` que otras cuentas puedan escribir. | REQ-079, REQ-060 | T42 |
| F8-6 | E | AT2 | En la portable, una DLL plantada junto al `.exe` (p. ej. en Descargas) se carga antes de `SetDefaultDllDirectories`. | Las mismas medidas de enlazado que F3-2 (`/DEPENDENTLOADFLAG:0x800`, `/DELAYLOAD` y canario `version.dll`; a fecha de T23 todavía no están, los cierra `dumpbin` en T35); además, en modo portable la carpeta del `.exe` no se añade a la búsqueda de DLL. | REQ-059, REQ-079 | T35, T42 |
| F8-7 | E | AT2 | La portable toca tareas programadas o el registro de Windows. | Sin tareas: la UI no las muestra, los comandos IPC devuelven `UnsupportedInPortable`, el CLI las rechaza; ninguna escritura en `HKCU`/`HKLM`; la detección solo lee la clave de desinstalación de `HKCU`. | REQ-079 | T42 |
| F8-8 | D | AT1 | Sin WebView2 la app falla en silencio. | Detección antes de crear la ventana y mensaje nativo. | REQ-079 | T42 |
| F8-9 | T | AT2 | La portable y la instalada limpian a la vez. | Comparten mutex de limpieza e instancia única. | REQ-079, REQ-078 | T42, T17 |
| F8-10 | T | AT2 | Las carpetas de trabajo de herramientas en `data\` portable escapan a las comprobaciones de antecesoras. | `run\<uuid>\` sigue en `%LOCALAPPDATA%\Spacewise\run\` en los dos modos. | REQ-079, REQ-077 | T42, T16 |

## 7. Cobertura por atacante

Cada atacante tiene al menos una amenaza con mitigación, REQ y tarea:

| Atacante | Amenazas (ejemplos) |
|----------|---------------------|
| AT1 Nombre malicioso | F1-1, F1-2, F1-4, F4-2, F4-3, F4-7, F6-3, F6-8 |
| AT2 Proceso local sin admin | F1-9, F3-1, F3-2, F4-1, F4-5, F6-5, F6-6, F8-1, F8-3, F8-4 |
| AT3 Release o dependencia comprometida | F1-3, F2-3, F3-3, F5-21, F7-1 a F7-8 |
| AT4 Red | F2-1, F2-2, F2-4, F2-5, F2-6, F2-7 |
| AT5 Herramienta externa manipulada o suplantada | F5-1 a F5-26 |

Y cada frontera F1 a F8 tiene amenazas en §6 con su mitigación, REQ y tarea.

## 8. Riesgos residuales

Lo que queda aunque todo lo anterior se cumpla. Se aceptan para el MVP y se revisan en T38.

1. **Configuración de usuario de cada herramienta** (REQ-077): `%USERPROFILE%\.npmrc`, `pip.ini`,
   `NuGet.Config` y `uv.toml` se respetan. Pueden mover la caché que la herramienta limpia. El caso más serio es
   `NuGet.Config` con `globalPackagesFolder` apuntando a otra carpeta: `dotnet nuget locals all --clear` vaciaría
   esa carpeta. Solo puede cambiarlos quien ya escribe en el perfil del usuario (fuera de alcance) o el propio
   usuario por error. Un `uv.toml`, un `pyproject.toml` o un `NuGet.Config` en una carpeta superior a la de trabajo tampoco se comprueba:
   tiene el mismo efecto y el mismo límite, porque esa carpeta cuelga del perfil.
2. **`%USERPROFILE%\.npmrc` y `.yarnrc` heredables** (REQ-055, REQ-077): son las dos excepciones de la comprobación
   de antecesoras. El `.npmrc` puede cambiar `cache`, `prefix` o el registro de `npm`, la carpeta de caché de `yarn`
   (`cache-folder`) y, con `global-pnpmfile`, hacer que `pnpm` ejecute un fichero. El `.yarnrc` solo se acepta sin
   ninguna opción. `yarn` 1 también lee `.yarn\config` y `.config\yarn\config` del perfil y `etc\yarnrc` y `etc\npmrc`
   junto a `node.exe`, que no se comprueban. Los del perfil solo puede escribirlos la misma cuenta; una carpeta de
   `node.exe` que el usuario puede escribir deja la herramienta en «versión desconocida».
3. **Biblioteca estándar de Python y DLL del SDK de .NET sin verificar** (REQ-055, REQ-077): `Lib`, `encodings` y
   `sdk<versión>` se cargan sin hash. Se limita lanzando `python.exe` y `dotnet.exe` solo si esas carpetas no
   admiten escritura del usuario; las instalaciones por usuario de Python y .NET quedan en «versión
   desconocida».
4. **`node.exe` y la carpeta de la herramienta frente a un administrador** (REQ-055): un admin puede cambiar
   `node.exe` firmado por otro firmado con su propio certificado de confianza, o la carpeta. Fuera de alcance.
5. **Código con la cuenta del usuario** (§3 y §4): puede cambiar el `spacewise-cli.exe` de la instalación por
   usuario (y con él la tarea programada), los ajustes, la definición de tareas y la configuración de las
   herramientas.
6. **Clave del updater y cuenta de GitHub robadas a la vez** (REQ-046, REQ-058): una release maliciosa firmada
   pasaría; queda la confirmación del usuario y, si existe, la firma Authenticode de producción (REQ-045,
   pendiente de decisión de pago).
7. **Código de build de dependencias Rust** (`build.rs`, macros procedurales): se ejecuta al compilar con los
   permisos del build. Lo limitan `cargo-deny`, Socket y las versiones exactas, no lo eliminan.
8. **Sin firma de producción hasta que se decida REQ-045**: SmartScreen avisará y un instalador suplantado solo se
   distingue por `SHA256SUMS` publicado en la misma release.
9. **Denegación de servicio por mutex** (F6-7): un proceso de la misma sesión puede retener el nombre y hacer que
   se salten limpiezas. No borra nada.
10. **Búsqueda de DLL del instalador NSIS** (F3-2): las medidas de enlazado de REQ-059 cubren `Spacewise.exe` y
    `spacewise-cli.exe`, no el instalador generado por NSIS. Si se ejecuta desde una carpeta donde alguien plantó
    una DLL (por ejemplo Descargas), depende de cómo limite NSIS su búsqueda de DLL. Lo puede plantar un proceso
    con la cuenta del usuario o un AT2 con escritura en esa carpeta.
11. **Borrado sin recheck entre handle y Papelera** (F4-1, H10 del checkpoint T19): entre la comprobación por handle
    y el movimiento del shell por ruta, algo creado en ese instante puede viajar a la Papelera. Es recuperable y solo
    lo provoca el mismo usuario.
12. **Ficheros plantados en un paquete verificado** (F5-4, H7 del checkpoint T19): el mismo usuario puede crear
    ficheros nuevos dentro de un paquete ya verificado. Se detectan con una segunda pasada al acabar el comando; el
    resultado queda como «no confiable a posteriori» y la operación no se revierte.
13. **Borrado de datos locales sin diálogo nativo** (F1-12, T23 A2): `delete_local_data` no pasa por un diálogo
    nativo, así que un JS comprometido puede borrar el registro de operaciones, las aprobaciones y los ajustes. El
    daño se limita a datos locales propios. Se acepta el riesgo; la operación se serializa con el mutex de limpieza.
    Por decisión del 2026-12-02 el comando quita también las tareas del Programador de tareas **del usuario actual**
    (`\Spacewise\<SID>\`, con la misma lógica que `tasks remove-all`; nunca las de otra cuenta) y el diálogo de
    confirmación de la UI lo avisa (T33). Las tareas se quitan **antes** de vaciar los datos, con el mutex y el hub en
    reposo, para que ninguna arranque a medio borrado; si quitarlas falla, el borrado de datos sigue y el fallo vuelve
    en `tasks_failed`. Un JS comprometido que llame al comando pierde, además, las tareas programadas propias.
14. **Almacén de pnpm cambiado durante su limpieza** (F5-27): otra cuenta con escritura en la raíz de la unidad puede
    añadir o apartar subcarpetas del almacén mientras pnpm lo recorre y, si acierta el instante, poner una unión en su
    lugar: pnpm borraría los ficheros del usuario que haya en el destino. Solo pasa al lanzar la limpieza a mano: la
    regla nunca corre desatendida. Es la misma carrera que tiene `pnpm store prune` lanzado a mano; no se puede cerrar desde fuera de pnpm.

## 9. Amenazas sin mitigación completa (se suben a la sesión principal antes de T20)

1. **Confirmaciones que viven solo en la UI** (F1-6): la doble confirmación del borrado definitivo (REQ-050) y la
   aprobación de una herramienta en «versión desconocida» (`confirm_unknown_tool`, REQ-076) las da la UI. Un JS
   comprometido (dependencia npm de AT3 o un XSS que se escape de REQ-056) puede llamar a `run_cleanup` con
   `permanent_ids` o a `confirm_unknown_tool` sin que el usuario haga clic. El daño está acotado (13 reglas
   regenerables; herramienta del plan guardado con su hash), pero no hay confirmación que el JS no pueda falsificar.
   **Propuesta**: que Rust muestre un diálogo nativo (como el de `export_oplog`, REQ-034) para esas dos acciones,
   con la lista y el tamaño en el caso del borrado definitivo y con ruta, hash y motivo en el de la herramienta.
   `isolation` no lo resuelve (ver §10). **Estado**: cerrada el 2026-12-02; el usuario eligió el diálogo nativo,
   ya en REQ-050, REQ-076, T20 y T31. No queda ninguna amenaza sin mitigación completa.

Cerradas en la ronda 4 de revisión del plan (2026-12-02): la carpeta portable que otros usuarios pueden escribir
(F8-5, DACL propia de `data\` en REQ-079 y T42) y las DLL de importación estática junto al `.exe` (F3-2 y F8-6,
`/DEPENDENTLOADFLAG` y `/DELAYLOAD` en REQ-059, T35 y T42). La búsqueda de DLL del instalador NSIS pasa a riesgo
residual (§8, punto 10).

## 10. Decisión sobre el patrón `isolation` de Tauri (REQ-057)

**Decisión: no se usa `isolation` en el MVP.** La configuración usa el patrón `brownfield` (el de por defecto).

**Motivo**:

- `isolation` mete un iframe aislado que intercepta los mensajes IPC y puede validarlos o rechazarlos en JS antes
  de que lleguen a Rust. Su valor está en apps cuyo IPC acepta datos peligrosos (rutas, URL, texto libre) y que
  confían en la UI para filtrarlos.
- En Spacewise esa validación ya está en Rust, que es más fuerte: ningún comando IPC lleva rutas, patrones,
  comandos, URL ni flags de regla (F1-4, F1-5, F2-8); los argumentos se validan por tamaño, enum e id
  (REQ-057); las capabilities no exponen `fs`, `shell`, `http` ni `opener`; la CSP prohíbe `unsafe-eval`,
  `unsafe-inline` y contenido remoto (REQ-056).
- No resuelve el hueco real (§9.1): el iframe no sabe si el usuario hizo clic, así que un JS malicioso en la
  ventana principal seguiría pudiendo mandar `run_cleanup` o `confirm_unknown_tool` a través de él. Lo que lo
  resuelve es una confirmación nativa desde Rust.
- Añade una segunda base de código JS que mantener y cifrado por mensaje, sin bajar ningún riesgo que no esté ya
  cubierto.

**Se revisa la decisión** si cambia cualquiera de estas condiciones: un comando IPC pasa a aceptar rutas, URL o
texto libre; la UI carga contenido remoto o de terceros; se añade un plugin de Tauri con acceso al sistema; o
T23/T38 encuentran un comando cuya validación en Rust no puede ser completa. La tarea T20 aplica esta decisión en
`tauri.conf.json`.

## 11. Mapa de requisitos a tareas

| Requisito | Tareas |
|-----------|--------|
| REQ-001, REQ-005, REQ-010 | T5, T6, T7 |
| REQ-019, REQ-020, REQ-035, REQ-062 | T11, T12, T21 |
| REQ-024, REQ-077 | T16, T19 |
| REQ-026, REQ-027, REQ-034, REQ-078 | T17, T18, T20, T31 |
| REQ-028, REQ-030 a REQ-033, REQ-050 | T10, T13, T14, T15 |
| REQ-036, REQ-044, REQ-045, REQ-053 | T35 |
| REQ-046, REQ-052, REQ-058 | T24, T32 |
| REQ-047, REQ-051, REQ-063 | T1, T2, T41, T35 |
| REQ-048, REQ-056, REQ-057 | T20, T28, T34 |
| REQ-049, REQ-060, REQ-064 | T21, T32, T42 |
| REQ-059 | T1, T20, T35 |
| REQ-061 | T6, T20 |
| REQ-065 | T36 |
| REQ-066 a REQ-072 | T18, T22, T33, T35 |
| REQ-073 a REQ-076 | T40, T41, T31 |
| REQ-079 | T42 |
| REQ-055 (este documento) | T4; revisión en T19, T23 y T38 |

## 12. Cambios de la 0.3.0 (`.sdd/changes/spacewise-0.3/`)

Esta sección amplía las fronteras F4, F5, F6 y F8 y añade F9. Lo anterior sigue vigente salvo donde se dice.

### F4 — Sistema de archivos (ampliado)

| Amenaza | STRIDE | Mitigación |
|---|---|---|
| F4-10 El modo experto se usa para borrar datos del sistema o credenciales | Tampering | Nivel Sistema compilado y siempre bloqueado (REQ-089); la orden manda ids de nodo, nunca rutas; el backend comprueba el nivel y los descendientes y revalida con REQ-031 por elemento (REQ-091) |
| F4-11 Una carpeta se sustituye por un junction entre el escaneo y la orden del modo experto o de duplicados | Tampering | Identidad `FileId` + volumen + `FILE_FLAG_OPEN_REPARSE_POINT` como en REQ-031; siempre a la Papelera |
| F4-12 El WebView comprometido enciende el modo experto y ordena borrados | Elevation | Encender exige TaskDialog nativo del backend; cada orden también (REQ-090, REQ-091); el modo se apaga al cerrar; tope de 50 elementos |
| F4-13 Deshidratar provoca pérdida de datos de la nube | Tampering | Solo atributos `PINNED`/`UNPINNED`, nunca borrar ni abrir; solo archivos `IN_SYNC` en raíces registradas (REQ-088) |
| F4-14 Borrar en un USB que se cambió por otro con la misma letra | Tampering | Serial del volumen de la vista previa comprobado en la revalidación (REQ-098) |
| F4-15 Borrado definitivo accidental en unidades de red (sin Papelera) | Tampering | Las unidades de red nunca son accionables (REQ-099) |

### F8 — Datos locales (ampliado)

| Amenaza | STRIDE | Mitigación |
|---|---|---|
| F8-6 El escaneo guardado expone nombres de archivos del usuario | Information disclosure | Fichero en `%LOCALAPPDATA%\Spacewise\scans\`, sin contenido de archivos, nunca sale del equipo; borrable desde Ajustes y con «Borrar datos locales»; política de privacidad actualizada (REQ-085) |
| F8-7 Un `.sws` manipulado hace fallar o engaña al motor | Tampering / DoS | Validación estricta al cargar (versión, tamaños, SHA-256, rangos, ciclos); un guardado es de solo lectura y no puede originar limpiezas (REQ-084, REQ-085) |
| F8-8 La actualización portable instala un zip ajeno | Tampering | Firma verificada con la clave pública incrustada del updater antes de tocar nada; cambio de `.exe` atómico en el arranque (REQ-101) |

### F5 — Proceso hijo (ampliado)

| Amenaza | STRIDE | Mitigación |
|---|---|---|
| F5-26 Para encontrar `pip` fuera del `PATH` se lanza un programa (`py.exe`, `pip.exe`, un alias de la Microsoft Store) o un `python.exe` que señala el registro o una carpeta por usuario | Spoofing / Elevation | Solo se miran ficheros, nunca se ejecuta nada para buscar. Orden: `pip.exe`/`pip3.exe` en un directorio absoluto del `PATH` (se usa el `python.exe` de su instalación, `<inst>\Scripts\pip.exe` → `<inst>\python.exe`); si está el lanzador `py` (`%WINDIR%\py.exe` o `%LOCALAPPDATA%\Programs\Python\Launcher\py.exe`), los intérpretes que elegiría según PEP 514 (`HKCU`, luego `HKLM`, el más nuevo primero), sin lanzar `py.exe`; `python.exe`/`python3.exe` del `PATH` saltando los alias de `%LOCALAPPDATA%\Microsoft\WindowsApps` y cualquier ejecutable vacío; `%LOCALAPPDATA%\Programs\Python\Python3*`; y PEP 514 si no se miró antes. Para cada intérprete, su `Lib\site-packages` y luego el `site-packages` de usuario de su versión (`%APPDATA%\Python\Python3XY`). Solo rutas absolutas, nunca el directorio actual ni el de la app. Lo que se lanza sigue siendo `python.exe -I -S -B -X pycache_prefix=… -c <fijo>` con el paquete `pip` verificado (F5-3, F5-12 a F5-14): firma, permisos de carpeta (F5-18; una instalación por usuario queda en «versión desconocida») y paquete fichero a fichero. Una herramienta que no aparece salta solo su regla, con motivo, en la vista previa, la limpieza y la tarea programada (REQ-024, REQ-074, REQ-077) |

### F6 — Programador de tareas y CLI desatendido (ampliado)

| Amenaza | STRIDE | Mitigación |
|---|---|---|
| F6-11 La limpieza programada actúa fuera de lo que el usuario vio: el CLI resolvía `{Projects}` con la carpeta detectada y no con la elegida en Ajustes (prueba en la PC del 2026-12-12: se aprobaron 60 MB y la tarea iba a mover 21,3 GB), o el ámbito vuelve a divergir por otra causa | Tampering | El CLI lee los marcadores del mismo `settings.json` y con la misma función que la app (`MarkerSettings`), junto a las exclusiones. Al guardar una tarea «limpiar», el backend guarda como conjunto aprobado los elementos (regla + ruta + tamaño) de la vista previa de esta sesión, por id de plan y nunca con rutas de la WebView; al ejecutarse solo actúa sobre esos elementos y lo demás se salta, se registra y se avisa. Freno de lo aprobado: si lo que va a mover supera lo aprobado en más de max(10 %, 256 MiB), no mueve nada. Una tarea «limpiar» de una versión anterior, sin conjunto aprobado, no limpia nada hasta guardarla de nuevo (REQ-105) |

### F9 — Ayudante elevado (nuevo)

| Amenaza | STRIDE | Mitigación |
|---|---|---|
| F9-1 Otro proceso del usuario o de otro usuario se conecta a la tubería y manda órdenes con admin | Elevation | La app crea la tubería: nombre aleatorio por lanzamiento, una sola instancia, sin clientes remotos y ACL solo para el SID del usuario. La app comprueba que quien se conecta es el proceso que acaba de lanzar; el ayudante comprueba que el otro extremo es su proceso padre y que su imagen es la app de su misma carpeta (REQ-092). Si la UAC se acepta con otra cuenta, la ACL deja fuera al ayudante y no se hace nada |
| F9-2 La app comprometida pide al ayudante borrar una ruta arbitraria | Elevation | Protocolo cerrado y tipado: solo ids de regla con `requires_admin` y volúmenes; nunca rutas ni argumentos; la acción de cada regla y su excepción a la lista protegida están compiladas (`crates/rules/src/elevated.rs`); las carpetas del sistema no se leen del entorno; lista protegida y REQ-031 vueltos a comprobar dentro del ayudante (REQ-092, REQ-093) |
| F9-3 Se sustituye `spacewise-helper.exe` en disco | Tampering | Instalación por usuario en `%LOCALAPPDATA%`: el atacante ya tendría la cuenta del usuario; la UAC muestra la ruta del binario. Sin firma de pago la UAC dice «editor desconocido» (riesgo residual aceptado por el usuario el 2026-12-12) |
| F9-4 El ayudante se queda vivo con admin | Elevation | Sale al terminar o tras 60 s sin órdenes; la app lo termina si no responde en 30 s; sin servicio ni tarea elevada |
| F9-5 Registros USN manipulados corrompen el árbol | Tampering | Solo se leen con el ayudante sobre el volumen local; si `UsnJournalID` no coincide o hay huecos, escaneo completo (REQ-094) |
| F9-6 Otro proceso del usuario se hace con la tubería de una sesión abierta para analizar y manda limpiezas | Elevation | El alcance (unidades y reglas) va fijado en la línea de comandos del ayudante, que es lo que acepta la UAC; lo que se sale se rechaza y cierra la sesión, y cada regla se ejecuta una sola vez (REQ-092) |
| F9-7 Una carpeta que cualquiera puede escribir (`C:\Windows\Temp`) queda vacía tras limpiarla y se convierte en un enlace | Elevation | Queda siempre un archivo `spacewise-keep-*` vacío que solo un administrador puede borrar: una carpeta con contenido no admite un punto de reanálisis (REQ-093) |
| F9-8 DISM u otra herramienta ejecuta lo que extrae en una carpeta temporal donde otros escriben | Elevation | `TEMP` es una carpeta de nombre aleatorio creada por lanzamiento con ACL solo para SYSTEM y Administradores; el resto del entorno se construye, no se hereda (REQ-093) |
| F9-9 Se cambia un disco virtual del perfil por un enlace mientras se compacta | Tampering | Las carpetas superiores quedan abiertas sin permitir renombrarlas y el archivo se vuelve a comprobar antes de tocarlo (REQ-093) |
| F9-10 El ayudante lee el disco en bruto: datos de archivos que el usuario no puede abrir, o una MFT dañada que lo haga fallar | Information disclosure / DoS | El volumen y el disco (`\\.\X:`, `\\.\PhysicalDriveN`) se abren solo para leer, con el número de disco que da Windows y sin salir del tramo del volumen. Solo se leen los clústeres de la MFT, su mapa de bits y sus listas de atributos; a la app solo van nombres, tamaños, fechas, atributos e ids. Cada desplazamiento del registro se comprueba (tests con registros dañados byte a byte); si no se entiende, escaneo normal (REQ-094) |

| Requisito | Tarea |
|---|---|
| REQ-082 a REQ-085 | T1, T2, T3 |
| REQ-088 | T10 |
| REQ-089 a REQ-091 | T5, T6 |
| REQ-092 a REQ-094 | T-PC2, T-PC3 |
| REQ-098, REQ-099 | T11 |
| REQ-101 | T12 |
| REQ-105 | T-FIX-SCHED |

## 13. Cambios de la 0.5.0 (`.sdd/changes/spacewise-0-5/`)

Añade F10. Los requisitos citados son los de la especificación de la 0.5.0.

### F10 — App ↔ servicio de informes ↔ GitHub (nuevo)

La app manda un informe de error a un servicio propio en Cloudflare Workers, que crea o actualiza un asunto del repositorio
público. El token de GitHub vive solo en el servicio.

| Amenaza | STRIDE | Mitigación |
|---|---|---|
| F10-1 El informe saca rutas, nombres o quién es el usuario | Revelación de información | Lista cerrada de campos. El mensaje solo lleva texto fijo del programa o una plantilla conocida de Rust con números; el resto es «message omitted». El lugar es relativo al proyecto o el nombre de la dependencia. La interfaz solo manda un tipo, nunca texto (REQ-012) |
| F10-2 Sale un informe sin permiso | Revelación de información | Se pregunta la primera vez; el permiso se vuelve a mirar justo antes de conectar; «Nunca» borra lo pendiente; volver a «Preguntar» convierte los reintentos en pendientes. Guardar otro ajuste no puede devolver un permiso retirado (REQ-013) |
| F10-3 Robo del token de GitHub | Suplantación | No está en la app, en el repositorio ni en la CI: solo como secreto del servicio. Permiso mínimo: asuntos de este repositorio. El servicio no escribe registros ni devuelve detalles (REQ-014) |
| F10-4 Alguien que no es la app llena el repositorio de asuntos o publica texto suyo | Manipulación / Denegación de servicio | Una app abierta no puede autenticarse, así que se limita el daño: 10 peticiones por minuto y origen (en IPv6, por /64), 10 asuntos nuevos por hora y 50 al día, contados aunque GitHub falle; solo se publican mensajes conocidos, y todo va en un bloque de código que no se puede cerrar ni menciona a nadie. `ENABLED` lo apaga (REQ-014) |
| F10-5 La interfaz abre una dirección elegida por un atacante | Elevación de privilegios | `open_link` recibe un identificador de una lista cerrada; la dirección la compone Rust (REQ-011) |
| F10-6 El material de la ventana deja ver el escritorio y estorba la lectura | Denegación de servicio | Solo el marco es translúcido; el contenido es opaco. Con contraste alto o sin transparencia se queda el sólido (REQ-017) |

**Riesgo residual aceptado.** Quien conozca la dirección del servicio puede gastar el cupo del día con informes falsos y
hacer que se pierdan los verdaderos. No afecta a los archivos ni a los datos de nadie. Cloudflare ve la dirección IP de
quien envía, como cualquier servidor.

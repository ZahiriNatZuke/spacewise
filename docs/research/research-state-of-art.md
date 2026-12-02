# Estado del arte: analizadores y limpiadores de disco (para una app de Windows)

Fecha de la investigación: 2026-12-02. Solo lectura, sin instalar nada. Cada afirmación lleva su fuente; lo que no pude confirmar está marcado como **(no verificado)**.

## 1. midudev: ¿hizo una app para analizar o limpiar el disco?

**Resultado: no la encontré. No hay evidencia de que exista.**

Lo que probé:
- GitHub: listé los 248 repos públicos de `midudev` con `gh api users/midudev/repos` y busqué por `disk|disco|clean|storage|space|mac|tauri|mole|sweep|limp|almacen`. Ninguno es una app de disco. Los únicos que casan por nombre son `s3-folder-upload` (subir carpetas a S3, 2016) y `contact-form-vercel-storage` (2023). Los más recientes son webs, talleres y utilidades de IA (`better-claude`, `console-lens`, `runonweb.ai`, `itsfree.ai`…). `gh search repos --owner midudev disk|clean` devuelve vacío. Fuente: https://github.com/midudev?tab=repositories
- Búsqueda de código en GitHub (`disk usage`, owner midudev): solo un tip de terminal en `100cosas.dev`.
- Búsquedas web (Brave y WebSearch) en español e inglés: «midudev limpiar disco mac», «midudev espacio disco app», «midudev disk space analyzer», «midudev app propia limpiar disco Mac youtube», «midudev twitter espacio en disco». Nada de una app suya. Solo salen tweets sobre `git clone --depth 1` y la clase de limpieza de Docker en JSCamp (https://www.jscamp.dev/devops-y-docker/mas-comandos-eliminar-contenedores-y-mas).
- **Lo único relacionado:** midudev **recomendó** (no creó) **Mole**, de Tw93. La web de Mole muestra testimonios de usuarios que dicen «gracias @midudev por el descubrimiento» y un embed de un post suyo con `brew install tw93/tap/mole` (https://mole.fit/ y https://mole.fit/ja/). Un usuario libera «más de 50 GB» con `mo clean`. No pude leer el tweet original ni la fecha **(no verificado)**.
- No pude buscar dentro de YouTube, Twitch ni X por falta de acceso (los buscadores no indexan directos largos). Si la mencionó dentro de un directo, no hay forma fiable de encontrarlo con estas herramientas. **Pregunta útil para el usuario:** si recuerda en qué video/directo lo vio, se puede transcribir con la skill de multimedia.

Conclusión: no hay una app de midudev que copiar. Mole (que él recomendó) sí es un buen referente, y está en la tabla.

## 2. Tabla comparativa

Leyenda: MFT = lectura directa de la tabla maestra de NTFS. «Recorrido» = enumeración normal con la API del sistema.

| App | Plataforma / licencia | Escaneo | Visualización | Limpieza y seguridad | Fuente |
|---|---|---|---|---|---|
| **WizTree** | Windows, gratis con código de apoyo | MFT en volúmenes NTFS; exige admin para la vía rápida; carpetas sueltas, por API normal | Treemap + listas | Borra a mano; sin limpieza guiada | https://www.diskanalyzer.com/faq |
| **WinDirStat** (2.x) | Windows, GPL v3 | «Escaneo acelerado NTFS» al ejecutar elevado | Treemap, sunburst, flame graph | Abrir/mover/borrar, herramientas de limpieza de Windows, compresión NTFS, deduplicar hardlinks, recuperar borrados. Muestra tamaño lógico y físico, gestiona hardlinks; en archivos de nube el tamaño físico queda en blanco | https://github.com/windirstat/windirstat |
| **TreeSize** (Free/Pro) | Windows; Free gratis personal, Pro desde 49 USD/usuario/año | La página no dice si usa MFT **(no verificado)** | Treemap, barras, tarta | Pro: duplicados, archivos grandes, filtros, borrar/archivar, línea de comandos | https://www.jam-software.com/treesize_free/ |
| **SpaceSniffer** | Windows, gratis y portable (v2.2.0.27) | La página no lo describe | Treemap con filtros por tipo, edad, tamaño y etiquetas | No menciona borrar | https://www.uderzo.it/main_products/space_sniffer/ |
| **Filelight** | KDE/Linux; también Windows (Store y builds nocturnos) | No descrito | Anillos concéntricos segmentados | Borrar archivos/carpetas grandes | https://apps.kde.org/filelight/ |
| **DaisyDisk** | macOS, 9,99 USD de por vida | Dicen ~15 s frente a ~1 min de la competencia y 6 min del Finder (dato de marketing) | Anillos concéntricos (sunburst) | Eliges tú; borrado permanente; «los archivos de sistema se protegen» | https://daisydiskapp.com/ |
| **GrandPerspective** | macOS | No pude cargar la web (dominio no resolvió) | Treemap | No verificado | n/d |
| **ncdu** | Terminal; 2.x en Zig | 2.5 añadió escaneo paralelo, **apagado por defecto** (`-t8`) | Lista de barras en terminal | Borrado interactivo | https://dev.yorhel.nl/ncdu |
| **gdu** | Terminal, Go | Paralelo pensado para SSD; `--sequential` para discos duros; hardlinks contados una vez; por defecto muestra uso en disco; `--exclusive-size` (qué libera borrar de verdad con clones) | Terminal + web UI | `d` borra, `D` papelera, `--no-delete` lo desactiva; en la web pide confirmación | https://github.com/dundee/gdu |
| **dua-cli** | Terminal, Rust, MIT | «Paralelo por defecto, satura el SSD». Opción `--deduplicate-apfs-clones` | Terminal | Borrar o mover a la papelera; `dua clean` detecta `node_modules`, `target`, cachés **sin borrar solo**; en repos Git exige que esté ignorado y sin archivos rastreados; `--ignore-from` para exclusiones; se puede desactivar el borrado permanente | https://github.com/Byron/dua-cli |
| **diskonaut** | Terminal, Rust, MIT | Indexa en memoria y se puede explorar mientras escanea | Treemap en terminal | Borra desde la interfaz y cuenta lo liberado | https://github.com/imsnif/diskonaut |
| **Czkawka / Krokiet** | Multiplataforma, Rust (Krokiet en Slint) | Duplicados por nombre, tamaño o hash, cachés para repetir | Listas | Duplicados, vacíos, grandes, temporales, imágenes y vídeos similares; sin internet ni estadísticas. La página no menciona papelera ni simulación | https://github.com/qarmin/czkawka |
| **BleachBit** | Multiplataforma, GPL v3 | n/a | Lista | Flujo **Vista previa → Borrar**; definiciones de limpieza en CleanerML y winapp2.ini | https://github.com/bleachbit/bleachbit |
| **CCleaner** | Windows/macOS, comercial (Avast) | n/a | n/a | Limpieza de basura y registro. En 2017 la versión 5.33 se distribuyó con malware, firmada con el certificado legítimo; ~2,27 millones de usuarios | https://blog.talosintelligence.com/avast-distributes-malware/ |
| **CleanMyMac** | macOS, desde 3,33 USD/mes | Smart Care: limpieza, amenazas, rendimiento, actualizaciones, espacio | La web no menciona vista de espacio | Desinstalar apps con restos, duplicados, archivos grandes. **No explica** cómo decide qué es seguro | https://macpaw.com/cleanmymac |
| **Mole** (Tw93) | macOS (app 19 USD, CLI libre GPL-3.0) y **versión Windows 19 USD** | n/d | Treemap con navegación en profundidad | Muestra qué va a borrar antes; `--dry-run` en todo lo destructivo; cachés permanentes por defecto (opción papelera); desinstalar y borrados de Analyze van a la papelera | https://mole.fit/ |
| **midda** (lacodda) | Windows, Rust + Tauri, MIT, v0.18 | Con admin: lee MFT, usa USN para mantener su índice; sin admin: recorrido | Treemap por cambio (rojo creció, verde liberó), bandas por edad | **El más parecido a lo que queremos**: cada hallazgo explica qué se pierde y cuánta cautela; mide lo que borrar libera de verdad (un `node_modules` de pnpm libera casi nada); registro de cada borrado; papelera o borrado según se regenere | https://github.com/lacodda/midda |
| **Storage Sense** (Windows) | Windows, integrado | n/a | Barra de uso en Configuración | **Apagado por defecto**; solo temporales, papelera y Descargas (si se configura); a OneDrive lo pasa a «solo en línea» tras 30 días; solo la unidad C: | https://support.microsoft.com/en-us/windows/manage-drive-space-with-storage-sense-654f6ada-7bfc-45e5-966b-e24aded96ad5 |
| **Almacenamiento de macOS** | macOS, integrado | n/a | Barra segmentada por categorías | «Datos del sistema» es el cajón de sastre; Optimizar almacenamiento con iCloud y herramientas para encontrar archivos | https://support.apple.com/en-us/102624 |

Apps recientes (2024-2026) de código abierto con Tauri o Electron, encontradas en la búsqueda: `sito-mac-cleaner` (Tauri 2 + React, barra de menús, macOS) https://github.com/sito8943/sito-mac-cleaner; `disk-doctor` (Tauri, audita basura de entornos de agentes: máquinas virtuales de Claude, `node_modules`, Ollama) https://github.com/midcurvelabs/disk-doctor; `MangoDisk` (multiplataforma, duplicados, desinstalar apps) https://github.com/harry0703/MangoDisk; `Radix` (macOS, rápido) https://github.com/colinvkim/Radix. No las probé; son referencia de que el nicho «Tauri + analizador seguro» ya existe, sobre todo en macOS. En Windows el competidor directo es **midda** (y Mole para Windows).

Observación de producto: Wired destaca una utilidad gratuita de código abierto para Mac que limpia cachés y modelos de Apple Intelligence (https://www.wired.com/story/this-totally-free-app-can-free-up-space-on-your-mac-purge/). La tendencia de 2026 es «limpiar basura de herramientas de desarrollo e IA», no solo archivos del usuario.

## 3. Técnica de escaneo en NTFS

### 3.1 MFT y USN
- NTFS guarda un registro por archivo en la MFT. Leerla en bloque (un volumen entero) evita una llamada de sistema por archivo, por eso WizTree escanea en segundos. Fuentes: https://www.diskanalyzer.com/faq (vía rápida solo con admin), https://windowsforum.com/news/wiztree-fast-ntfs-mft-scans-explained-admin-setup-folder-modes-and-windirstat.447023/. No hay benchmark repetible publicado; los «2,5 s para 200 GB» son una prueba de un reseñista.
- **Hace falta administrador** para abrir el volumen en bruto (`\\.\C:`) y leer la MFT. Sin admin, todas las apps (WizTree, WinDirStat, midda) caen al recorrido normal. Fuentes: WizTree FAQ, WinDirStat y midda arriba.
- Para una carpeta suelta, WizTree usa la API normal y la MFT solo para volúmenes completos (WindowsForum, arriba).
- El **diario USN** registra cada cambio del volumen (https://learn.microsoft.com/en-us/windows/win32/fileio/change-journals). midda lo usa para actualizar su índice sin reescanear (https://github.com/lacodda/midda). Sirve para rescaneos incrementales.
- Crates de Rust que leen MFT y USN: `ntfs-reader` (MFT en memoria + diario USN, necesita Windows para pruebas con volumen real) https://docs.rs/crate/ntfs-reader/0.4.6, `usn-journal-rs` https://docs.rs/usn-journal-rs/0.4.0/src/usn_journal_rs/lib.rs.html, `ntfs-core` (Rust puro) https://docs.rs/crate/ntfs-core/0.7.1. **Antes de adoptar uno hay que pasar Socket (umbral 0,7) y revisar mantenimiento**; no los auditamos aquí.
- La lectura de la MFT es una lectura **solo lectura** del volumen; el riesgo es de corrección (parsear mal, archivos sin ruta padre, registros reutilizados), no de daño. La reconstrucción de rutas necesita el número de referencia del padre y comprobar la secuencia.

### 3.2 Recorrido normal y paralelismo
- dua es «paralelo por defecto» (https://github.com/Byron/dua-cli); gdu paraleliza en SSD y ofrece modo secuencial para discos duros (https://github.com/dundee/gdu); ncdu solo añadió escaneo paralelo en la 2.5 y lo deja apagado (https://dev.yorhel.nl/ncdu). Regla: en SSD, un pool de hilos por directorio; en disco duro giratorio, secuencial o pocos hilos para no destrozar la búsqueda. Detectar el tipo de disco es parte del diseño **(recomendación nuestra, no de una fuente)**.
- En Rust el patrón habitual es `jwalk`/`ignore`/`walkdir` (no verificado aquí; confirmar y auditar en Socket).

### 3.3 Tamaño en disco frente a tamaño lógico
- El tamaño en disco no es el tamaño lógico: archivos comprimidos NTFS y archivos dispersos (sparse) ocupan menos, y todo se redondea al tamaño de clúster. `GetCompressedFileSize` devuelve el tamaño comprimido o disperso real, y el tamaño normal si no lo está (https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getcompressedfilesizew). Atributos: sparse 0x200, comprimido 0x800 (https://learn.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants).
- WinDirStat muestra tamaño lógico y físico (https://github.com/windirstat/windirstat); gdu usa uso en disco por defecto y `-a` para aparente.
- Mostrar al usuario lo que **libera de verdad borrar** es la función más valiosa: gdu lo llama `--exclusive-size` (clones/reflinks) y midda mide lo que libera de verdad un `node_modules` enlazado (fuentes arriba).

### 3.4 Hardlinks
- Un hardlink son varias rutas al mismo archivo en el mismo volumen; no pueden apuntar a directorios (https://learn.microsoft.com/en-us/windows/win32/fileio/hard-links-and-junctions). Hay que contar cada archivo **una sola vez** (clave: número de volumen + ID de archivo) o se infla el total. gdu lo hace y lo marca (https://github.com/dundee/gdu); WinDirStat los gestiona y puede deduplicar a hardlinks.
- Caso importante en Windows: **WinSxS** está lleno de hardlinks, así que el Explorador sobrestima su tamaño. Microsoft dice que no se borra a mano y que se reduce con `DISM /StartComponentCleanup`, con `/AnalyzeComponentStore` para el tamaño real (https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/clean-up-the-winsxs-folder). `/ResetBase` impide desinstalar actualizaciones (misma fuente).

### 3.5 Junctions, symlinks y puntos de reparse
- Las junctions son puntos de reparse que enlazan directorios (incluso entre volúmenes locales); los symlinks y los puntos de montaje también (https://learn.microsoft.com/en-us/windows/win32/fileio/hard-links-and-junctions, https://learn.microsoft.com/en-us/windows/win32/fileio/reparse-points). Hay un límite de 63 puntos de reparse por ruta.
- **Regla:** no seguir ningún punto de reparse (`FILE_ATTRIBUTE_REPARSE_POINT` 0x400) al descender; contarlo como entrada de tamaño casi cero y mostrar su destino. Así se evitan bucles y dobles conteos. dua tampoco sigue los symlinks salvo la raíz (https://github.com/Byron/dua-cli).
- Los puntos de reparse no son solo symlinks: también son nube, deduplicación y compresión WOF. Microsoft avisa de que muchas apps fallan ante cualquier punto de reparse (https://learn.microsoft.com/en-us/windows/win32/cfapi/build-a-cloud-file-sync-engine). Distinguir por la etiqueta de reparse, no tratarlos todos igual.

### 3.6 Archivos solo en la nube (OneDrive, Google Drive)
- Los marcadores de posición de OneDrive usan puntos de reparse y ocupan ~1 KB; **se hidratan (descargan) automáticamente cuando una app los abre o lee** (https://learn.microsoft.com/en-us/windows/win32/cfapi/build-a-cloud-file-sync-engine). La política de hidratación es el máximo entre la de la app y la del proveedor (misma fuente).
- Atributos para detectarlos **sin abrirlos**: `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` (0x400000) significa «no está completo en local; leer cuesta más, descarga»; `FILE_ATTRIBUTE_RECALL_ON_OPEN` (0x40000, solo aparece en la enumeración de directorios) significa «no tiene representación local». También `OFFLINE` (0x1000), `PINNED` (0x80000) y `UNPINNED` (0x100000) (https://learn.microsoft.com/en-us/windows/win32/fileio/file-attribute-constants).
- **Regla:** al escanear, leer solo metadatos de la enumeración (nunca abrir el archivo, ni calcular hashes, ni generar miniaturas, ni vista previa) y marcarlo como «solo en la nube, 0 bytes locales». WinDirStat deja en blanco el tamaño físico de los archivos de nube y escanea nubes listando metadatos sin descargar (https://github.com/windirstat/windirstat).
- Detalle de Microsoft: el sistema oculta los puntos de reparse de la nube a las apps normales salvo a procesos con imagen bajo `%systemroot%` o que activen un modo de compatibilidad (`RtlSetProcessPlaceholderCompatibilityMode`) (misma página). Hay que **probar con OneDrive real** que nuestro proceso ve y distingue los marcadores; no asumirlo.
- «Liberar espacio» de un archivo de nube es **deshidratar**, no borrar. Storage Sense ya lo hace pasando a «solo en línea» tras 30 días (https://support.microsoft.com/en-us/windows/manage-drive-space-with-storage-sense-654f6ada-7bfc-45e5-966b-e24aded96ad5). Google Drive para escritorio: no encontré documentación sobre cómo marca sus archivos de streaming; **(no verificado)**, probar en una máquina real.

### 3.7 Podar y agregar ramas pequeñas para la visualización
- Ninguna fuente consultada lo documenta como técnica formal; es consenso de diseño **(recomendación nuestra)**: guardar el árbol completo en el índice pero **enviar a la interfaz solo los N nodos más grandes por nivel** y agrupar el resto en un nodo «otros (N elementos, X GB)» que se expande bajo demanda. Esto acota memoria y número de rectángulos del treemap. gdu ya hace algo parecido: sin `--top` ni `--depth` guarda solo totales de primer nivel con memoria constante (https://github.com/dundee/gdu).
- Escaneo progresivo: mostrar resultados mientras escanea (como diskonaut, https://github.com/imsnif/diskonaut).

## 4. Seguridad y funciones imprescindibles

### 4.1 Rutas que nunca se tocan
No encontré una lista oficial de Microsoft de «rutas intocables»; la lista siguiente es **recomendación nuestra**, apoyada en lo que sí dice la documentación:
- `C:\Windows\` completo salvo operaciones por API oficial. **WinSxS** nunca se borra a mano; solo `DISM /StartComponentCleanup` (https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/clean-up-the-winsxs-folder).
- `C:\Windows\System32\`, `DriverStore\FileRepository`, `Boot`, `Program Files`, `ProgramData` (salvo cachés conocidos), `$Recycle.Bin`, `System Volume Information`, `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`.
- Perfiles de usuario (Documentos, Escritorio, Imágenes, Descargas) por defecto en modo **solo mostrar**, nunca recomendar borrado automático. Storage Sense solo toca Descargas si el usuario lo configura (https://support.microsoft.com/en-us/windows/manage-drive-space-with-storage-sense-654f6ada-7bfc-45e5-966b-e24aded96ad5).
- Carpetas con `.git`: dua las omite y solo propone borrar cachés ignorados y sin archivos rastreados (https://github.com/Byron/dua-cli).
- Implementación: lista de denegación **dura en código** (no configurable por el usuario) y comprobada con la ruta canónica (resolver symlinks, junctions, `..` y mayúsculas) justo antes de borrar, no solo al escanear.

### 4.2 Papelera frente a borrado definitivo
- La API oficial de papelera es `IFileOperation` (sustituye a `SHFileOperation`); solo funciona en hilo STA (https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ifileoperation). La página no detalla los límites (unidades de red, archivos demasiado grandes que se saltan la papelera); **verificarlo con pruebas** antes de prometer «deshacer».
- Patrón de las apps buenas: gdu separa `d` (permanente) de `D` (papelera) y tiene `--no-delete` (https://github.com/dundee/gdu); dua puede desactivar el borrado permanente por configuración (https://github.com/Byron/dua-cli); Mole manda las desinstalaciones y borrados de Analyze a la papelera, pero las cachés se borran **permanentemente** por defecto, con opción de papelera (https://mole.fit/); midda borra permanentemente solo lo que se regenera y manda el resto a la papelera (https://github.com/lacodda/midda).
- **Recomendación:** papelera por defecto para todo lo que no sea una caché regenerable; borrado definitivo solo para cachés conocidas y con confirmación distinta. Si el archivo está en OneDrive, borrarlo borra también la copia en la nube (comportamiento de sincronización, **no verificado aquí**): avisarlo.

### 4.3 Vista previa, confirmación, exclusiones, simulación, registro y deshacer
- **Vista previa → confirmar:** BleachBit lo hace así (https://github.com/bleachbit/bleachbit); Mole muestra qué va a borrar antes (https://mole.fit/).
- **Simulación (dry-run):** Mole lo ofrece en todo lo destructivo; Mole aclara que no deshace nada (https://mole.fit/).
- **Exclusiones:** dua usa patrones tipo gitignore (`--ignore-from`) (https://github.com/Byron/dua-cli); midda admite reglas propias (https://github.com/lacodda/midda).
- **Registro de borrados:** midda registra cada borrado y toma instantáneas antes y después (https://github.com/lacodda/midda). Mole advierte de que no puede recuperar archivos (https://mole.fit/).
- **Deshacer:** solo es real si se usa papelera; un registro permite saber qué se borró y desde dónde restaurar. Para un borrado definitivo no hay deshacer: hay que decirlo claro.
- Confirmación con peso real: mostrar el espacio **que se libera de verdad** (no la suma de tamaños), por lo que explicamos en 3.3.

### 4.4 Privilegios mínimos
- Admin solo para la vía rápida de la MFT (WizTree y WinDirStat piden «ejecutar elevado»; midda lo hace opcional) (fuentes en 3.1). Sin admin debe funcionar todo, más lento.
- **Recomendación:** el proceso principal y la interfaz **no corren elevados**. Si se quiere MFT, un ayudante separado y mínimo (solo lectura del volumen, canal restringido) que se lanza bajo petición con UAC y se cierra al terminar. No hay fuente que lo compare; es práctica general de privilegio mínimo.
- Las acciones de limpieza que requieren admin (p. ej. `DISM /StartComponentCleanup`) se delegan a herramientas del sistema, no se reimplementan.

### 4.5 Limpieza del registro de Windows
- **Está desaconsejada.** Microsoft no da soporte a los limpiadores de registro, no puede garantizar que se arreglen los problemas que causen, y avisa de que pueden dañar el registro y a veces obligar a reinstalar Windows (KB 2563254: https://support.microsoft.com/kb/2563254; resumen en búsqueda, no pude leer la página completa). Windows 11 sigue sin traer limpiador de registro propio (según un blog de proveedor de 2026, fuente secundaria).
- Contexto: CCleaner, el limpiador más conocido, tuvo el incidente de 2017 (https://blog.talosintelligence.com/avast-distributes-malware/). El incidente no es de la limpieza de registro, pero ilustra el riesgo de confianza.
- **Recomendación:** **no incluir limpieza de registro**. Ganancia de espacio prácticamente nula y riesgo alto. Convertirlo en argumento de marca («no tocamos el registro»).

### 4.6 Firma de código y falsos positivos de antivirus
- Firmar no basta: un binario nuevo puede mostrar aviso de SmartScreen hasta que su hash o su certificado acumulen reputación; los certificados EV ya no dan reputación automática; el servicio **Artifact Signing** (antes Trusted Signing) es lo que Microsoft recomienda para distribución fuera de la Store, con la salvedad de que no garantiza reputación inmediata (https://learn.microsoft.com/en-us/answers/questions/5855805/artifact-signing-account-with-public-trust-certifi y https://learn.microsoft.com/et-ee/windows/apps/package-and-deploy/smartscreen-reputation). Hay hilos de 2026 con regresiones de reputación tras un cambio de CA intermedia (https://learn.microsoft.com/en-us/answers/questions/5855708/trusted-signing-regression-in-smartscreen-reputati); son fuentes de comunidad, no oficiales.
- Microsoft no acepta ficheros de desarrolladores para una «lista conocida»; la reputación sale de la telemetría (hilo de Microsoft Q&A, comunitario). Bitwarden atribuyó avisos de Defender a una rotación de certificado (https://community.bitwarden.com/t/windows-desktop-cli-microsoft-defender-notice/96853).
- La guía de Tauri para firmar en Windows cubre certificados OV, Azure Key Vault y `signCommand` personalizado (https://v2.tauri.app/distribute/sign/windows/); no trata el servicio Artifact Signing ni los problemas de 2026.
- Una app que **borra archivos y abre el volumen en bruto** se parece a malware para una heurística: firmar siempre, publicar con versiones reproducibles, enviar muestras a Microsoft como falso positivo **(vía recomendada, sin garantía)**, no empaquetar con empaquetadores/ofuscadores, y evitar descargar y ejecutar código en caliente.

### 4.7 Telemetría
- Czkawka destaca que no tiene acceso a internet ni recoge estadísticas (https://github.com/qarmin/czkawka). Mole y midda no declaran telemetría en las páginas leídas **(no verificado)**.
- Los datos que llevó el malware de CCleaner 5.33 (nombre del equipo, IP, software instalado) muestran lo sensible que es el inventario de una máquina (https://blog.talosintelligence.com/avast-distributes-malware/).
- **Recomendación:** cero telemetría por defecto; si se añade, opt-in, sin rutas ni nombres de archivo. Sin llamadas de red en el escáner. Las rutas de archivos de usuario son datos personales.

## 5. Recomendaciones para nuestra app

### Imprescindibles
1. **Escaneo en dos modos:** recorrido paralelo sin admin (por defecto) y MFT opcional con admin, con USN para rescaneos incrementales. Mostrar resultados mientras escanea.
2. **Contar bien:** hardlinks una vez (ID de archivo + volumen), tamaño en disco (compresión, sparse, clúster) además del lógico, no seguir puntos de reparse, no entrar en bucles.
3. **Nube sin hidratar:** leer solo atributos (`RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN`, `OFFLINE`, `PINNED/UNPINNED`); nunca abrir ni hashear esos archivos. Probar con OneDrive real.
4. **«Lo que se libera de verdad»:** mostrar en cada recomendación el espacio realmente recuperable (hardlinks, clones, WinSxS).
5. **Visualización estilo almacenamiento de macOS:** barra segmentada por categorías (Aplicaciones, Documentos, Fotos, Vídeos, Sistema, Cachés, Desarrollo, Otros) con las recomendaciones debajo. Categorías por reglas de extensión y ruta; tratar «Sistema» como solo lectura.
6. **Seguridad de borrado:** lista de rutas intocables fija y comprobada con la ruta canónica en el momento de borrar; papelera por defecto (`IFileOperation`); vista previa y confirmación con el tamaño real; registro de cada acción.
7. **Sin registro de Windows:** no incluir limpieza de registro.
8. **Sin telemetría por defecto** y firma de código desde la primera versión pública.
9. **Privilegios mínimos:** interfaz sin elevar; ayudante elevado separado y solo lectura para la MFT.

### Deseables
- Simulación (dry-run) y exclusiones por patrones (como dua y Mole).
- Detección de basura de desarrollo (`node_modules`, `target`, cachés de pnpm/npm/pip/cargo, Docker, WSL) con las reglas de seguridad de dua (ignorado por Git y sin archivos rastreados) y de midda (explicar qué se pierde y qué tan seguro es).
- Antigüedad de archivos («fósiles»), crecimiento entre escaneos (midda) y vista por edad.
- Duplicados con hash en dos pasos (tamaño, luego hash) y opción de convertir a hardlink (WinDirStat, midda); nunca borrar automáticamente.
- Acciones de sistema por herramientas oficiales (`DISM /StartComponentCleanup`, Storage Sense, Liberador de espacio).
- Deshidratar archivos de OneDrive en vez de borrarlos.
- Podado del árbol (top N por nivel + nodo «otros») para el treemap.

### Trampas que hay que evitar
- **Hidratar la nube sin querer:** abrir, hashear, generar miniaturas o vista previa de un marcador de OneDrive descarga el archivo y puede llenar el disco.
- **Borrar WinSxS o DriverStore a mano:** rompe actualizaciones y drivers. Microsoft solo admite DISM.
- **Contar mal:** sumar WinSxS por tamaño lógico, o seguir junctions (doble conteo y bucles).
- **Borrado permanente por defecto** (como las cachés de Mole): si hay un error de clasificación, no hay vuelta atrás.
- **Confiar en la ruta del escaneo al borrar:** el sistema de archivos cambia entre el escaneo y el borrado; revalidar.
- **Elevar toda la app** para tener la MFT: amplía la superficie de ataque y empeora la reputación.
- **Prometer «deshacer» sin probarlo:** papelera no existe en unidades de red ni para archivos enormes (comprobar los límites de `IFileOperation`, que la documentación no detalla).
- **Heurísticas de «seguridad» opacas:** CleanMyMac no explica cómo decide qué es seguro; el valor de midda es justamente explicarlo por hallazgo.
- **Cantos de sirena de marketing:** «limpia tu PC y acelera Windows» arrastra la fama de CCleaner y de los limpiadores de registro; vender transparencia y espacio recuperable real.
- **Falsos positivos de antivirus:** la firma no garantiza reputación de SmartScreen; planificar versiones firmadas, envío de muestras y una página de explicación.

### Posicionamiento
El competidor directo en Windows es **midda** (Rust + Tauri, MFT, explica qué es seguro, 0 estrellas, v0.18) y **Mole para Windows** (de pago, 19 USD). La diferencia posible está en la **calidad de la interfaz** (barra segmentada tipo macOS + recomendaciones), que ninguno de los dos tiene según lo leído, y en la transparencia de seguridad.

## Anexo: límites de esta investigación
- No encontré ni pude leer contenidos de YouTube, X ni Twitch de midudev; solo buscadores.
- GrandPerspective: la web no resolvió. ncdu, Filelight y CleanMyMac: la página no describía escaneo ni hardlinks; marcado «no descrito».
- Las afirmaciones sobre Google Drive, borrar archivos de nube y límites de la papelera quedaron sin verificar.
- Los crates de Rust no se auditaron en Socket; hay que hacerlo antes de adoptarlos.

# Research: Spacewise: analizador y limpiador de disco para Windows

Fecha: 2026-12-02. Fuentes de esta investigación (todas en el repo):

- [SOA] `docs/research/research-state-of-art.md`: competencia, técnica de escaneo NTFS, seguridad, firma.
- [UF] `docs/research/research-user-feedback.md`: quejas, incidentes de borrado, lecciones.
- [INV] `docs/research/disk-inventory.md`: inventario real de C: y D:, candidatos, zonas prohibidas, tiempos.
- [RULES] `docs/rules/disk-rules-seed.json`: 47 reglas semilla (contadas con `node`, ver «Hechos medidos»).
- [L1] petición literal en `brief.md`, y decisiones del usuario recogidas en el encargo de este paso.

## Current behavior

El proyecto está vacío: en `D:\Projects\spacewise` solo hay `.git`, `.sdd/` y `docs/` (investigación y reglas).
No hay código, manifiestos (`package.json`, `Cargo.toml`), ni CI. Todo lo que sigue se crea desde cero.

Lo que existe hoy fuera del proyecto, y que la app tiene que superar:

- **Limpieza manual hecha hace meses** (la que hay que replicar): está codificada como 47 reglas en [RULES]. Campos
  por regla: `id`, `name_es`, `name_en`, `category`, `path_patterns`, `risk`, `method`, `command`,
  `requires_admin`, `regenerates`, `notes`.
- **Escaneo ingenuo** con PowerShell 7 + C# [INV §7]: C: sin `uv\cache` ni Docker en 265 s; D:\Projects en 47 s;
  D: en 41 s. El recorrido completo de C: (3,6 a 4,8 millones de ficheros, casi todos de `uv\cache`) pasa de
  10 minutos [INV §1]; el usuario midió unos 30 minutos en un intento anterior (dato del encargo).
- **Herramientas existentes**: WizTree/WinDirStat (rápidas con MFT, pero exigen admin y cuentan doble los
  hardlinks de WinSxS [UF §1.2]), midda (Rust + Tauri, el competidor más parecido [SOA L40]), Storage Sense.

### Hechos medidos

- C: usa 285 GiB; D: usa 653 GiB [INV §2, §3].
- Recuperable estimado: seguro ~90 GiB, revisar ~127 GiB, peligroso ~140 GiB [INV §5].
- `uv\cache`: la suma por archivo da 154,6 GiB pero lo exclusivo es como mucho ~31 GiB por hardlinks a los
  `.venv` [INV §1]. Es el caso de prueba real de «conteo correcto».
- Reglas semilla: 47. Por riesgo: `seguro` 27, `revisar` 14, `peligroso` 6. Por método: `delete` 22,
  `command` 22, `recycle` 3. Con `requires_admin`: 16; sin admin: 31. Las `peligroso` son `prefetch`,
  `messaging-media`, `package-cache`, `pagefile`, `hiberfil`, `winsxs` (cuatro de ellas de categoría
  `info-only`).
- Varias reglas `command` no son comandos ejecutables sino instrucciones manuales (p. ej. `jetbrains-toolbox`:
  «Desinstalar versiones viejas desde Toolbox»; `pagefile`: ruta en Configuración avanzada). Hay que
  distinguir «comando ejecutable» de «guía».
- Los patrones de ruta usan variables de entorno (`%LOCALAPPDATA%`, `%SystemRoot%`…) y marcadores propios
  (`{Projects}`, `{DriveD}`, `{SteamLibrary}`) que la app tiene que resolver por detección o configuración.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| Motor de escaneo (Rust, crate `scanner`) | No existe | Nuevo: recorrido paralelo sin admin desde la raíz de cada disco fijo, solo metadatos, sin seguir reparse points, tamaño en disco y lógico, hardlinks una vez, nube sin hidratar | [SOA §3.2–3.6], [INV §1, §7] |
| Modelo de árbol y poda (Rust) | No existe | Nuevo: árbol agregado; nodos pequeños se suman en «otros» y no se detallan; la UI recibe solo los N mayores por nivel | [L1] «un directorio que pesa poco se descarta», [SOA §3.7] |
| Motor de reglas (Rust, crate `rules`) | Reglas en JSON sin consumidor | Nuevo: carga y valida `disk-rules-seed.json`, resuelve variables, evalúa candidatos y tamaño exclusivo | [RULES] |
| Motor de limpieza (Rust, crate `cleaner`) | No existe | Nuevo: dry-run, papelera por defecto (`IFileOperation`), lista de rutas protegidas fija revalidada con ruta canónica al borrar, comandos con argv fijo sin shell, registro de operaciones | [SOA §4.1–4.3], [UF lecciones 1–3, 12] |
| Clasificación por categorías | No existe | Nuevo: mapa ruta → categoría (Sistema, Apps, Juegos, Desarrollo, Archivos personales, Temporales, Nube, Otros, Libre) para la barra segmentada | [L1] «similar a como lo grafica macOS» |
| UI (React + TypeScript en Tauri 2) | No existe | Nuevo: vista por disco con barra segmentada y recomendaciones; explorador navegable (sunburst o treemap); vista previa y confirmación; historial de operaciones | [L1], [SOA §5 Posicionamiento] |
| i18n | No existe | Nuevo: catálogos `es` y `en` para UI; reglas ya traen `name_es`/`name_en`; documentación en ambos idiomas | [L1] «documentación y UI en español e inglés» |
| Empaquetado y firma | No existe | Nuevo: instalador NSIS de Tauri por usuario, Authenticode (certificado de prueba en desarrollo; Azure Artifact Signing en producción, pendiente de decisión), firma de actualizaciones de Tauri | [L1] «La app debería ir firmada», [SOA §4.6] |
| Cadena de suministro | No existe | Nuevo: pnpm endurecido (`pnpm-workspace.yaml`), versiones exactas, `Cargo.lock` versionado, Socket ≥ 0,7 para toda dependencia npm y crate | Reglas globales del usuario |
| Ayudante elevado (MFT/USN, reglas admin) | No existe | **Fase 2**, fuera de este cambio | Decisión del usuario; [SOA §4.4] |

## Existing conventions

No hay código previo; las convenciones vienen de las reglas del usuario y de las decisiones tomadas:

- Código, identificadores, nombres de crates, commits y ficheros en inglés. UI y documentación en español e
  inglés, con i18n desde el primer componente (sin cadenas sueltas en el código).
- pnpm como gestor, endurecido en `pnpm-workspace.yaml` (`ignoreScripts: true`, `minimumReleaseAge`,
  `allowBuilds`, `verifyStoreIntegrity: true`, `saveExact: true`), `packageManager` fijado, versiones exactas
  sin `^` ni `~`, `pnpm install --frozen-lockfile` en CI.
- Rust 1.100 con toolchain MSVC (ya instalados). `Cargo.lock` versionado. Workspace con crates separados para
  que el motor se pruebe sin la UI.
- Comandos pesados (build, tests, `tsc`) de uno en uno en la máquina, con `bash ~/.claude/scripts/pesado.sh`.
- Secretos (clave privada de actualizaciones de Tauri, credenciales de firma) cifrados con DPAPI de usuario en
  `~\.claude\secrets\_shared\<VAR>.dpapi` y pasados por variable de entorno; nunca en el repo ni en `tauri.conf`.
- Las reglas semilla usan `risk` en español (`seguro`, `revisar`, `peligroso`); el código las mapea a enums en
  inglés (`Safe`, `Review`, `Dangerous`) y añade `Blocked` para las rutas protegidas.

## Dependencies and integrations

Directas (a confirmar con Socket ≥ 0,7 antes de añadir cada una; nada auditado todavía):

- **Tauri 2** (CLI, `@tauri-apps/api`, plugin `updater` para actualizaciones firmadas). WebView2 de Windows
  como runtime de la UI.
- **React + TypeScript** con Vite. Visualización: candidatos `d3-hierarchy` (layout de sunburst/treemap, sin
  dependencias) dibujado con SVG o Canvas propio; evitar bibliotecas de gráficos pesadas.
- **i18n**: `i18next` + `react-i18next`, o una solución propia mínima si Socket no las aprueba.
- **Rust**: `windows` (crate oficial de Microsoft para Win32: `FindFirstFileExW`/`GetFileInformationByHandleEx`
  con `FileIdExtdDirectoryInfo`, `GetCompressedFileSizeW`, `GetFinalPathNameByHandleW`, `IFileOperation`,
  `GetDriveTypeW`, `GetDiskFreeSpaceExW`), `rayon` o pool propio para el paralelismo, `serde`/`serde_json`.
  Recorredores genéricos (`jwalk`, `walkdir`) no dan el ID de archivo ni el tamaño en disco en Windows sin
  abrir cada archivo; se propone enumerar con la API nativa [SOA L60 lo deja sin verificar].
- **Crates MFT/USN** (`ntfs-reader`, `usn-journal-rs`, `ntfs-core`) [SOA L55]: solo fase 2.
- **Herramientas externas** que invocan las reglas `command` (`uv`, `npm`, `pnpm`, `yarn`, `pip`, `dotnet`,
  `npx playwright`, `huggingface-cli`): opcionales; si no están en `PATH`, la regla cae a su método alternativo
  o queda como guía.
- **Firma**: `signtool` del Windows SDK; certificado de prueba creado con `New-SelfSignedCertificate -Type
  CodeSigningCert`; en producción Azure Artifact Signing vía `signCommand` de Tauri [SOA L123].
- **Red**: ninguna salvo la comprobación de actualizaciones (dominio fijo, sin identificadores).

Límites de configuración: datos de la app en `%LOCALAPPDATA%\Spacewise\` (preferencias, caché del último
escaneo, registro de operaciones). Nada en `HKLM`; nada en el registro salvo lo que el instalador por usuario
necesite para desinstalarse.

## Decisiones de alcance: MVP frente a fases siguientes

**MVP (este cambio)**, todo sin admin:

1. Escaneo paralelo de todos los discos fijos (`DRIVE_FIXED`), C: primero, con resultados progresivos y
   cancelación. Motivo: el usuario lo pidió («C: principalmente y luego D:, en general todos los discos») y sin
   admin es la única vía disponible sin ayudante.
2. Conteo correcto: tamaño en disco y lógico, hardlinks una vez por `(volumen, FileId)`, sparse/comprimidos con
   su tamaño real, reparse points sin seguir, nube detectada por atributos y contada como 0 bytes locales.
   Motivo: es la queja número uno de la competencia [UF §1.2] y el caso `uv\cache` (154,6 frente a ~31 GiB)
   lo hace visible en la máquina del usuario.
3. Poda del árbol para la vista, barra segmentada por categorías, recomendaciones y explorador navegable.
4. Motor de reglas con las 47 reglas semilla cargadas. Se pueden **ejecutar** en el MVP las 31 reglas sin
   admin salvo las `peligroso` (solo informativas). Las 16 que piden admin se muestran con su tamaño, su
   explicación y la acción oficial que el usuario puede lanzar a mano (p. ej. Liberador de espacio, DISM),
   sin ejecutarlas. Motivo: replica la limpieza pedida en la parte que no exige elevar y no abre la puerta a
   reimplementar operaciones de sistema [SOA §4.4].
5. Seguridad del borrado completa (papelera por defecto, vista previa, dry-run, rutas protegidas revalidadas,
   sin seguir enlaces, sin hidratar nube, registro, sin registro de Windows, cero telemetría). Motivo:
   inamovible según el usuario y lecciones 1–5 de [UF].
6. i18n es/en, instalador firmado (certificado de prueba) y actualizaciones firmadas.

**Fase 2** (cambio SDD aparte): ayudante elevado separado y mínimo, lanzado bajo petición con UAC, para (a)
escaneo rápido por MFT y rescaneo incremental por USN, y (b) las 16 reglas `requires_admin` (temporales de
Windows, caché de Windows Update, Delivery Optimization, WER, volcados del kernel, `Optimize-VHD`, etc.).
Motivo: exige diseñar un canal IPC restringido y auditar crates de MFT; el MVP ya es útil sin ello y el modo
sin admin es el que debe funcionar siempre [SOA L111].

**Fase 3 o posterior**: duplicados con hash, deshidratar archivos de OneDrive («solo en línea»), historial y
crecimiento entre escaneos, exclusiones definidas por el usuario con patrones, limpieza programada, unidades
extraíbles y de red, firma de producción con Azure Artifact Signing (cuando el usuario decida pagarla).

**Nunca**: limpieza del registro de Windows [SOA §4.5], borrado manual de WinSxS [SOA L69], telemetría.

## Decisiones técnicas tomadas aquí (y por qué)

- **Enumeración nativa por directorio** con `GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)` sobre el
  handle del directorio: devuelve en un solo viaje nombre, atributos, `EndOfFile`, `AllocationSize` y `FileId`
  sin abrir los archivos. Evita abrir 5 millones de handles (lento) y no hidrata la nube porque nunca se abre
  un archivo de datos. El conteo de enlaces (`NumberOfLinks`) solo se consulta, abriendo con
  `FILE_READ_ATTRIBUTES` y `FILE_FLAG_OPEN_REPARSE_POINT`, para los candidatos de limpieza al calcular lo que
  se libera de verdad.
- **Deduplicación de hardlinks** por `(número de serie del volumen, FileId)`: la primera ruta visitada suma, las
  demás cuentan 0 y quedan marcadas. Coste estimado: un conjunto de identificadores de 128 bits para los
  archivos con más de un enlace; como no sabemos cuáles lo son sin abrirlos, el plan debe decidir entre
  guardar todos los `FileId` (≈ 16 B × 5 M ≈ 80 MB más el overhead del hash) o un filtro por volumen. Se
  fija un tope de RAM en la spec y se mide.
- **Paralelismo**: pool de hilos por directorio en SSD; secuencial o pocos hilos en disco giratorio, detectado
  con `IOCTL_STORAGE_QUERY_PROPERTY` (`IncursSeekPenalty`) [SOA L59].
- **Poda**: el motor guarda totales de todos los directorios, pero solo detalle de los nodos que superan
  `max(0,5 % del padre, 64 MiB)`; el resto se agrega en un nodo «otros» con número de elementos y tamaño, que
  la vista no expande. La UI recibe como mucho 40 hijos por nodo. Umbrales ajustables en el plan tras medir;
  [INV §7] usó 0,3 GiB en C: y 1 GiB en D:, que se queda corto para la vista de un directorio pequeño.
- **Hueco «sin contabilizar»**: `usado del volumen − suma escaneada` (MFT, `System Volume Information`,
  instantáneas, carpetas sin acceso) se muestra como su propia categoría para que la barra cuadre con
  Windows, igual que «Datos del sistema» en macOS.
- **Papelera**: `IFileOperation` con `FOFX_RECYCLEONDELETE`, en hilo STA. Mover a la papelera **no libera
  espacio** hasta vaciarla; la UI debe decirlo y separar «movido a la papelera» de «liberado».
- **Comandos de reglas**: ejecutable resuelto en `PATH` contra una lista permitida, argv fijo de la regla, sin
  `cmd /c` ni PowerShell, con tiempo máximo y salida al registro de operaciones.
- **Rutas protegidas**: lista fija compilada en el binario (no editable por el usuario), unión de [SOA §4.1] y
  [INV §6]. Se comprueba al proponer, al previsualizar y otra vez justo antes de cada borrado, sobre la ruta
  final obtenida con `GetFinalPathNameByHandleW` de un handle abierto con `FILE_FLAG_OPEN_REPARSE_POINT`, y
  rechazando cualquier componente que sea reparse point.
- **Unidades**: base 1024 con las etiquetas que usa el Explorador de Windows («GB»), para que los números del
  usuario cuadren con Windows; en la ayuda se aclara que son GiB.

## Risks and unknowns

Hechos confirmados:

- Sin admin no se puede leer la MFT; todas las apps caen al recorrido normal [SOA L52].
- Los placeholders de OneDrive se hidratan si una app abre o lee su contenido [SOA L77].
- Los limpiadores que siguen junctions han borrado carpetas personales (BleachBit #1702, Escritorio) y
  perfiles enteros (BleachBit, 173 GB) [UF §3].
- Firmar no da reputación inmediata de SmartScreen; Artifact Signing tampoco la garantiza [SOA L121].
- Mover a la papelera no libera espacio (comportamiento de Windows).

Supuestos que hay que validar en el plan o al implementar:

- **Tipo de disco de C:** se asume SSD (no medido). Las cifras de rendimiento de la spec valen para SSD; en
  disco giratorio solo se exige progreso visible y que no empeore respecto al recorrido secuencial.
- **Visibilidad de la nube**: Microsoft oculta los reparse points de nube a procesos normales salvo modo de
  compatibilidad [SOA L80]. Hay que probar con OneDrive real que el escáner ve los atributos `RECALL_*`.
  Google Drive para escritorio: sin documentación, no verificado [SOA L81].
- **Límites de `IFileOperation`**: archivos demasiado grandes para la papelera o unidades sin papelera; la
  documentación no los detalla [SOA L98]. Si Windows no puede reciclar, la app no debe caer en borrado
  definitivo en silencio.
- **Memoria con ~5 millones de entradas**: la estimación (detalle solo de lo podado + totales por directorio +
  conjunto de `FileId`) apunta a menos de 1 GB; hay que medirlo con `uv\cache` sin excluir.
- **Comandos externos** (`npm cache clean --force`, `uv cache prune`…) pueden cambiar de sintaxis entre
  versiones; la regla debe comprobar que la herramienta existe y registrar su código de salida.
- **Falsos positivos de antivirus** por ser una app nueva que borra archivos [UF §1.6]: se mitiga con firma,
  sin empaquetadores/ofuscadores y sin descargar código en caliente; el envío de muestras es manual y sin
  garantía.
- **Crates y paquetes npm sin auditar**: ninguno pasó Socket todavía [SOA L172].
- **Seed con `{Projects}`, `{DriveD}`, `{SteamLibrary}`**: resolver por detección (`libraryfolders.vdf` de
  Steam, raíces de proyectos con `.git`) o configuración; si no se resuelve, la regla queda desactivada.
- Riesgo de producto: midda (Rust + Tauri) ya cubre parte; la diferencia buscada es la calidad de la UI y la
  transparencia de seguridad [SOA L166].

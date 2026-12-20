# Research en la PC: mediciones previas de Spacewise 0.3.0 (T-PC0)

Medido el 2026-12-12 entre las 11:36 y las 11:45 (hora de Uruguay), sin admin y sin cambiar código del
producto. Commit 2280883 (código de la 0.2.1). Equipo: Ryzen 5 7600, 32 GB de RAM, Windows 11 build 26200;
C: y D: son NVMe con NTFS.

## Qué cambia para el plan

1. **El `.sws` de C: cabe, pero en crudo es mayor de lo estimado**: 541 MiB lo que hay hoy en el `Tree` y
   727 MiB con los campos que añade REQ-082 (`research.md` estimaba 250–400 MB). Comprimido con XPRESS_HUFF
   queda en unos 125 MiB, dentro de los 80–150 MB estimados, y la compresión tarda menos de 2 s.
2. **Cargarlo de una vez rompería el límite de 1 GB de REQ-041**: fichero descomprimido y árbol a la vez serían
   unos 1,24 GiB. Hay que descomprimir por bloques directamente sobre el árbol.
3. **OneDrive no está instalado**: T-PC4 (REQ-088) no se puede probar aquí hasta instalarlo e iniciar sesión.
4. **Google Drive no aparece en `SyncRootManager`**, ni siquiera con carpetas en espejo. REQ-087 necesita otra
   forma de detectarlo.
5. **El diario USN es de solo 32 MB en las dos unidades**: en C: puede dar para unas horas, así que el rescaneo
   por USN de REQ-094 caería a menudo en escaneo completo.
6. **No hay USB conectado**; la prueba de SMB sí se puede hacer contra la propia PC.

## 1. Escaneo y tamaño del `Tree`

`spacewise-cli bench <unidad>` en release, dos pasadas. La segunda va con la caché de Windows caliente. La
primera no es un arranque en frío controlado.

| Medida | C: | D: |
|---|---|---|
| Entradas | 6 962 720 | 1 324 060 |
| Carpetas | 951 084 | 123 392 |
| En disco (atribuido) | 294,5 GB | 744,7 GB |
| Sin acceso | 144 | 8 |
| Tiempo total, 1.ª / 2.ª pasada | 32,2 s / 12,7 s | 2,4 s / 1,5 s |
| Memoria pico (`PeakWorkingSetSize`) | 884 617 216 B (844 MiB) | 279 232 512 B (266 MiB) |
| `Tree::memory_bytes()` | 532 924 896 B (508 MiB) | 184 331 314 B (176 MiB) |

El pico de C: deja unos 115 MB hasta el límite de 1 GB de REQ-041 (la verificación del MVP dio 817 MiB).

### En crudo

Binario de prueba fuera del repo, enlazado con `spacewise-scanner`. Serializa en memoria; no deja ningún volcado
con nombres en el disco.

| Sección | C: | D: |
|---|---|---|
| Nodos (40 B cada uno) | 265,6 MiB | 50,5 MiB |
| Nombres UTF-16 | 242,6 MiB (media 18,3 caracteres) | 125,3 MiB (media 49,6) |
| Enlaces duros (`linked` + `group_len`) | 32,9 MiB (4 157 557 rutas, 313 323 grupos) | 4,4 MiB (492 150 rutas, 181 457 grupos) |
| **Total del `Tree` actual** | **541 MiB** | **180 MiB** |
| `FileId` + fecha + atributos (28 B por entrada) | 185,9 MiB | 35,4 MiB |
| **Total con lo que pide REQ-082** | **727 MiB** | **216 MiB** |

`Tree::memory_bytes()` no cuenta los enlaces duros: en C: se queda corto en 32,9 MiB. El `Tree` tampoco conserva
`FileId`, fecha ni atributos (se pierden en `Tree::from_scan`). T1 tiene que guardarlos en algún sitio, y
mantenerlos en memoria suma 186 MiB en C:.

### Comprimido con la Compression API

Bloques de 16 MiB, un solo hilo. Solo mide la compresión: no incluye escribir en disco ni el SHA-256.

| Sección | C: XPRESS_HUFF | C: LZMS | D: XPRESS_HUFF | D: LZMS |
|---|---|---|---|---|
| Nombres | 57,5 MiB | 39,1 MiB | 45,7 MiB | 34,9 MiB |
| Nodos por filas (40 B) | 58,2 MiB | 35,3 MiB | 11,2 MiB | 7,2 MiB |
| Nodos por columnas (24 B) | 22,9 MiB | 16,0 MiB | 5,0 MiB | 3,6 MiB |
| `FileId`, fecha y atributos por columnas | 44,5 MiB | 35,8 MiB | 9,6 MiB | 7,9 MiB |
| **Total por columnas** | **125 MiB** | **91 MiB** | **60 MiB** | **46 MiB** |
| Tiempo del total por columnas | 1,4 s | 87 s | 0,7 s | 31 s |

- «Por columnas» guarda padre, longitud del nombre, marcas, categoría y tamaños. Primer hijo, hermano siguiente
  y posición del nombre no se guardan porque se recalculan al cargar.
- «Por filas» lleva a cero el hermano siguiente, que no es accesible desde fuera del crate: su tamaño real
  comprimido sería algo mayor.
- Los enlaces duros no están en los totales comprimidos: se pueden reconstruir desde el `FileId`.

**Recomendación para T1**: columnas y XPRESS_HUFF. LZMS ahorra 34 MiB en C: a cambio de 86 s más de CPU.

## 2. OneDrive

- `HKLM\...\Explorer\SyncRootManager` existe y está **vacía**: 0 raíces y, por tanto, ningún proveedor.
- El cliente no está instalado: no hay `OneDrive.exe`, proceso, entrada de desinstalación ni cuentas en
  `HKCU\Software\Microsoft\OneDrive\Accounts`.
- Descargado y sincronizado: **0 GB**. Ninguna entrada de C: ni de D: lleva marca de «solo en la nube».
- Quedan restos que engañan: la carpeta `%USERPROFILE%\OneDrive` (0 archivos) y la variable de entorno
  `OneDrive`, que apunta a ella. La app no debe deducir de ellas que OneDrive está activo.
- El servicio `CldFlt` (Cloud Files) está en marcha.

## 3. Google Drive para escritorio

- Versión 135.0.1.0, en ejecución, con una cuenta.
- **«Mi unidad» va en modo stream**: está montada en `G:` y ninguna raíz local está marcada como «Mi unidad».
- **Además sincroniza dos carpetas de la PC**: `%USERPROFILE%\Documents` y `%USERPROFILE%\Pictures`. Son archivos
  locales normales: 1 889 archivos y 652 MB según su base de datos. El modo se deduce de las tablas internas
  `roots` y `mirror_item`, que Google no documenta.
- `%LOCALAPPDATA%\Google\DriveFS` ocupa **377 MB** (1 307 archivos). De ellos, la caché de contenido
  (`content_cache`) son **107,5 MB**; el resto es sobre todo bases de datos y registros. Aquí hay poco que liberar.
- `G:` se presenta como disco **fijo** (`DriveType` 3) con **FAT32**, y sale en `Win32_LogicalDisk` pero no en
  `Get-Volume`. El tipo de unidad no basta para reconocerla como nube.

## 4. USB y red para probar

- **USB NTFS: no hay ninguno conectado.** Solo están los dos NVMe. T-PC5 necesita que se conecte uno.
- **SMB: no hay unidades de red asignadas ni conexiones abiertas**, pero `\\localhost\D$` se lista sin elevar.
  Sirve para una primera prueba de REQ-099, por ruta UNC o asignándole una letra. No sustituye a un servidor
  remoto: no reproduce latencia, cortes ni otros sistemas de archivos.

## 5. Diario USN

`fsutil usn queryjournal` funciona sin admin en las dos unidades.

| Campo | C: | D: |
|---|---|---|
| `UsnJournalID` | `0x01dca50f443fdfaa` | `0x01da4bc9ff526c9f` |
| Primer USN | `0x0000000b65000000` | `0x00000003f2000000` |
| Siguiente USN (11:44) | `0x0000000b67162a68` | `0x00000003f45ce988` |
| Tamaño máximo | 32 MB | 32 MB |
| Incremento de asignación | 8 MB | 8 MB |
| Versiones de registro | 2 a 4 | 2 a 4 |

En unos 7 minutos, con una compilación pequeña de por medio, C: escribió 607 KB de diario, unos 5 MB por hora. A
ese ritmo, 32 MB duran entre 6 y 7 horas. Es una muestra corta y solo da el orden de magnitud: T-PC3 debería
medir un día entero. Para REQ-094, el escaneo completo sin admin ya tarda entre 13 y 32 s en C:, que es el
tiempo que el rescaneo por USN tendría que mejorar.

## Sin medir

- Tiempo de escribir y volver a cargar el `.sws`, y pico de memoria al cargarlo: T-PC1, cuando exista el formato.
- Arranque en frío de verdad (tras reiniciar).

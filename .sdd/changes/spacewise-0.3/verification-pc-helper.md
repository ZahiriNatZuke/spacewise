# Verificación en la PC: ayudante elevado, MFT y USN (T-PC2, T-PC3)

Hecha el 2026-12-12 entre las 12:36 y las 12:42 (hora de Uruguay) con `crates/helper/examples/manual.rs`, una sola
UAC aceptada por el usuario y los binarios de release. Mismo equipo que `research-pc.md`.

## Ayudante (REQ-092, REQ-093)

| Comprobación | Resultado |
|---|---|
| La UAC aparece y la sesión conecta | Sí |
| `windows-temp` | Hecho: 7 elementos, 0,8 MB |
| `windows-update-cache` | Hecho: 45 elementos, 387 MB; el servicio quedó como estaba y en la carpeta solo el guarda |
| `delivery-optimization` (cmdlet oficial) | Hecho: 2,3 GB |
| Sale solo tras 60 s sin órdenes | Sí: la orden siguiente da «tubería cerrada» y no queda proceso |
| La tubería solo deja entrar a un cliente y a este usuario | Tests automáticos (ACL del objeto real; con la ACL de otro SID, acceso denegado) |

Sin probar a mano: abrir la tubería desde otra cuenta de Windows, aceptar la UAC con otra cuenta, y las reglas de
hibernación, almacén de componentes, instalación anterior y discos virtuales.

## MFT y USN (REQ-094)

Medido el 2026-12-12 entre las 13:53 y las 14:03 (hora de Uruguay), con binarios de release y los discos NVMe de este
equipo. La primera versión (`FSCTL_ENUM_USN_DATA` más listar cada carpeta) tardaba 9,2 s en D: y 107,2 s en C:, más que
el escaneo normal, y se sustituyó por la lectura del `$MFT` en bruto.

### Tiempo: la app sin admin con el ayudante real

`crates/helper/examples/manual.rs`, hasta tener el árbol, dos veces cada uno y alternando. No cuenta aceptar la UAC.

| Unidad | Entradas (MFT) | Normal | MFT | MFT frente al normal |
|---|---|---|---|---|
| D: | 1 376 848 | 1,63 y 1,52 s | 1,21 y 1,23 s | 23 % menos |
| C: | 7 045 512 | 13,52 y 13,10 s | 8,58 y 9,59 s | 32 % menos |

Reescaneo USN de C: (54 carpetas cambiadas): 1,55 s; refleja el archivo creado y no el creado y borrado.

En D:, unos 0,6 s de los 1,2 s son leer 1,4 GB de MFT: el límite es el disco. El ayudante llega a unos 770 MB de memoria
en C: mientras dura el escaneo, aparte de la app, y los suelta al salir.

### Mismo árbol

`crates/scanner/examples/mft_compare.rs` compara los dos árboles ruta a ruta, ambos con admin:

| | D: | C: |
|---|---|---|
| Archivos en los dos árboles | 1 246 391 | 6 078 145 |
| Diferencia del total en disco | 0,05 % | 3,5 % |
| De ella, en carpetas que el normal no puede abrir | Toda | 10,69 GB de 10,87 GB |
| Diferencia en los archivos que ven los dos | 0,26 MB (71 archivos) | 185 MB, 0,06 % (604 archivos) |
| Solo en el escaneo normal | 0 | 2 (creados o borrados entre uno y otro) |

- Las carpetas que el escaneo normal no puede abrir, ni con admin, son sobre todo `System Volume Information`
  (10,46 GB en C:). Por eso el total de C: no baja del 0,1 %: lo que ven los dos sí.
- En los archivos comunes, lo que difiere en C: son sobre todo archivos abiertos (bases de datos, registros, temporales):
  el listado de la carpeta aún dice 0 y la MFT ya tiene el tamaño real.

### Por qué se lee del disco y no del volumen

La primera lectura de `\\.\X:` hace que Windows escriba antes lo que tiene pendiente. Justo tras un escaneo normal, que
cambia la fecha de último acceso de cada carpeta, eso llegó a sumar más de 10 s en C: y la MFT perdía (17 a 23 s).
Leyendo los mismos clústeres desde el disco no hay espera y el tiempo no depende de lo anterior. Lo que el disco aún no
tenga se sabe por el diario (últimos 10 minutos) y esos registros se piden a Windows uno a uno.

Un archivo reciente con tantos nombres o fragmentos que su lista de atributos no cabe en el registro tiene esa lista en
clústeres que quizá aún no están escritos. CI lo detectó (faltaban 200 nombres); esos archivos se abren por su id, solo
para leer atributos, y Windows da sus nombres, tamaños y etiqueta.

Se usa el volumen, más lento pero correcto, si está cifrado (BitLocker), si no es un solo tramo de un disco o si el diario
no llega a 10 minutos atrás. Si tampoco se puede, escaneo normal.

### Archivos comprimidos por Windows (Compact OS, `compact /exe`)

Su contenido está en un flujo aparte (`WofCompressedData`) y el principal figura vacío. CI lo detectó: en su imagen de
Windows faltaban 5 GB. Ahora cuenta lo que ocupa ese flujo, igual que `GetCompressedFileSize`. El escaneo normal depende
de lo que diga el listado de la carpeta: en este equipo, un archivo recién comprimido figura con 0 bytes en disco.

### Tests con admin

Los 13 de `mft_usn.rs` pasan con admin en C: y en D: de este equipo, leyendo del disco (y en CI, que también lo tiene): mismo árbol que el recorrido con un
archivo de 201 nombres (varios registros), comprimidos, dispersos, junctions y archivos creados, ampliados, renombrados y
borrados un instante antes.

Sin probar a mano: BitLocker, discos giratorios, volúmenes repartidos en varios discos y discos con registros de 4 KB.

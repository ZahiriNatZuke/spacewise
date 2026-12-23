# Hallazgos: motor de análisis de disco

Revisado: `crates/scanner/src/` (`walk`, `tree`, `tree/patch`, `entry`, `names`, `chunked`, `reparse`, `cloud`, `sizing`, `hardlinks`, `progress`, `prune`, `view`, `syncroots`, `disk_fault`, `cancel`, `strategy`, `mft`, `mft/record`, `mft/index`, `usn`, `persist`, `ffi/dir`, `ffi/enum`, `ffi/volume`, `ffi/size`, `ffi/compress`), `crates/diaglog/src/lib.rs`, y por encima los llamadores (`crates/helper/src/serve.rs` y `client.rs`, `src-tauri/src/ipc/scan.rs` y `saved.rs`).
No revisado: `categorize.rs`, `digest.rs`, `ffi/sha256.rs`, parte de `volumes.rs` y los ejemplos (no se llegó a leerlos). `testkit` solo por su uso en las pruebas. Nada se ha ejecutado ni medido: todo sale de leer el código.

## Hallazgos

### SCAN-1 · media · seguridad
**Un byte dañado en un análisis guardado puede pedir hasta 4 GiB de memoria antes de comprobar nada**
- Dónde: `crates/scanner/src/persist.rs:816-839` (`BlockReader::next_block`)
- Qué pasa: `stored` se lee del fichero como `u32` y se hace `self.stored.resize(stored, 0)` en la línea 822; la comprobación `stored == raw` / `stored < raw` llega después, en el `match`. El hash se comprueba al final de la carga.
- Escenario: un `.sws` con los bytes 4-7 de la cabecera de un bloque alterados (disco dañado o fichero manipulado). Al abrir el análisis guardado, o al usarlo de base de un reanálisis, se reservan y ponen a cero hasta 4 GiB. Si Windows no los da, Rust aborta el proceso (un fallo de reserva no es un pánico que se pueda capturar), así que `discard` no llega a borrar el fichero y el fallo se repite al volver a abrirlo. Incumple el REQ-010 de `audit-hardening` («ni una reserva de memoria mayor que el límite»).
- Arreglo propuesto: rechazar `stored == 0 || stored > raw` antes del `resize`. Ampliar `crates/scanner/tests/load_limits.rs`, que solo altera los `HEADER_LEN` primeros bytes, para que altere también las cabeceras de bloque.
- Confianza: alta

### SCAN-2 · media · funcionamiento
**El reanálisis rápido como administrador abre las carpetas de capas de contenedores que el recorrido normal evita**
- Dónde: `crates/scanner/src/usn.rs:256-301` (`send`), `crates/scanner/src/mft.rs:218-229` (`list_folder`); la defensa solo está en `crates/scanner/src/walk.rs:75-82` y `:537`
- Qué pasa: `never_enter` solo lo usa `walk.rs`. El reanálisis por diario abre por id cada carpeta con cambios y, si una fue renombrada o movida, todo lo que tiene debajo, sin excluir `Containers\Layers` ni `BaseImages`.
- Escenario: análisis de C: como administrador, uso de Windows Sandbox o de contenedores que cree, renombre o cambie carpetas de una capa, y nuevo análisis como administrador. El ayudante lista esas carpetas y provoca los ficheros abiertos en `System` hasta reiniciar que `container_layers` documenta (unos 92 000 por pasada completa a una capa; aquí, en proporción a las carpetas listadas).
- Arreglo propuesto: si una carpeta por listar está dentro de esas raíces, no abrirla: responder `Gap` y leer la MFT entera, que no abre carpetas. Prueba: `usn::changes` con una carpeta excluida que cambia no la lista.
- Confianza: alta en que se abren; media en la cantidad (no se ha medido en un reanálisis)

### SCAN-3 · baja · funcionamiento
**Si no se puede rotar el registro, cada línea nueva borra una copia antigua y se pierde**
- Dónde: `crates/diaglog/src/lib.rs:223-225` y `:276-291`
- Qué pasa: `rotate` borra la copia más vieja y desplaza las demás antes de mover el fichero actual. Si ese último `rename` falla, devuelve error con `size` aún por encima del límite, y la escritura siguiente repite el desplazamiento.
- Escenario: `spacewise.log` llega a 10 MB mientras otro programa lo tiene abierto sin permitir renombrarlo. Tras unas pocas líneas desaparecen las cuatro copias y no se escribe nada hasta que se suelta.
- Arreglo propuesto: si la rotación falla, reabrir el fichero actual y seguir añadiendo, y no desplazar las copias hasta poder mover el actual (moverlo primero a un nombre temporal). Prueba: abrir el log sin `FILE_SHARE_DELETE`, forzar varias escrituras y comprobar que las copias siguen.
- Confianza: alta

### SCAN-4 · baja · funcionamiento
**Los discos NTFS con clústeres de 2 MB nunca se leen por la MFT**
- Dónde: `crates/scanner/src/ffi/volume.rs:170-176`; el límite viene de `BLOCK_BYTES` en `crates/scanner/src/mft/index.rs:29-31`
- Qué pasa: se rechaza todo clúster mayor de 1 MiB como «unknown NTFS volume», pero Windows 10 (1709 en adelante) permite formatear NTFS con clústeres de hasta 2 MB.
- Escenario: disco formateado con `format /A:2048K`, analizado como administrador: la persona acepta la UAC, el ayudante falla y se hace el análisis normal, más lento y sin lo que no puede abrir.
- Arreglo propuesto: subir a 2 MiB el límite y `BLOCK_BYTES`. Prueba unitaria de `MftMap::pieces` con ese tamaño de clúster.
- Confianza: alta en el rechazo; el límite de Windows es conocimiento general, no comprobado aquí

## Dudas (sin confirmar)
- **La más importante: el reanálisis rápido podría perder el tamaño de carpetas que ni un administrador puede abrir.** Si `list_folder` devuelve error, `crates/scanner/src/tree/patch.rs:142-146` borra todos los hijos de la carpeta y la marca ilegible, aunque la MFT la hubiera medido; desde ahí queda cerrada (líneas 105-109) hasta otra lectura completa. El ayudante no activa `SeBackupPrivilege` (no aparece en el repo), y `verification-pc-helper.md` de la 0.3 midió 10,46 GB en `System Volume Information` de C:, inaccesible incluso con admin. Falta saber si se llega a ese caso: `with_ancestors` (`usn.rs:285-287`) descarta la carpeta si tampoco se le pueden pedir los atributos por id. Comprobación: análisis de C: como administrador, un cambio dentro de esa carpeta (crear un punto de restauración), segundo análisis como administrador y comparar su tamaño. Si baja a 0, sería media. Arreglo: ante un error distinto de «ya no existe», conservar los hijos o pedir la MFT completa.
- El reanálisis abre carpetas por id sin mirar si son de nube sin poblar (`usn.rs:256-301`; `DIR_OPTIONS` en `ffi/dir.rs:273` no lleva `FILE_OPEN_NO_RECALL`). El recorrido normal sí las salta. Podría pedir al proveedor la lista de nombres; no se ha confirmado con OneDrive.
- Un fichero de nube descargado a medias: `mft/index.rs:519-525` solo lo marca «en la nube» si ocupa 0 bytes, y el recorrido normal lo marca por atributos y cuenta 0. Los dos análisis podrían dar tamaños distintos.
- Enlaces duros: NTFS puede tener tamaños atrasados en las carpetas de los otros nombres del fichero. El recorrido toma el tamaño del primer nombre en orden (`hardlinks.rs`), que puede ser el atrasado; la MFT da el real.
- Memoria del ayudante con un USB NTFS manipulado: `mft/index.rs:306` reserva 40 bytes por registro según `mft_bytes`, hasta `u32::MAX` registros. `MftMap::new` exige que los tramos cubran ese tamaño, pero no que estén dentro del volumen ni que no se repitan. Falta saber si Windows monta un volumen así.
- `check_links` (`persist.rs:886`) no exige que un padre sea carpeta. Un `.sws` falsificado con hash correcto podría provocar un pánico por índice en `tree.rs:427` al aplicarle un reanálisis. Solo lo puede hacer quien ya escribe en la carpeta de datos.
- `SeenIds::new` (`progress.rs:129`) dice que Windows pone a cero la memoria al usarla, pero la rellena elemento a elemento: puede costar 32 MiB por análisis. Sin medir.
- El registro oculta `USERNAME`, no el nombre de la carpeta de `USERPROFILE`, que difiere en cuentas renombradas. No se ha encontrado una línea concreta que escriba esa ruta.

## Lo que está bien
- MFT, listas de atributos, tramos y USN: desplazamientos comprobados, bucles acotados, sin recursión; las lecturas en bruto no salen del volumen.
- Los bloques `unsafe` leídos pasan tamaños y alineación correctos, y cada handle se cierra al soltarse.
- El árbol guardado se comprueba entero (índices, ciclos, totales y hash) y se escribe de forma atómica.
- La cancelación se mira en cada carpeta y bloque; al cancelar, la app cierra el ayudante en unos 2 s como mucho.
- Si el diario no cubre el intervalo o los enlaces duros no cuadran, se vuelve al análisis completo.

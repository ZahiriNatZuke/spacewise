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

| Unidad | Escaneo | Entradas | Tamaño | Tiempo |
|---|---|---|---|---|
| D: | MFT | 1 378 452 | 752,95 GB | 9,2 s |
| D: | Normal | 1 345 092 | 752,46 GB | 1,6 s |
| C: | MFT | 7 046 222 | 323,09 GB | 107,2 s |
| C: | Normal | 6 964 628 | 292,48 GB | 32,3 s |
| C: | Reescaneo USN (149 carpetas cambiadas) | 7 046 256 | 323,11 GB | 1,7 s |

- D: difiere en un 0,07 % (criterio: ±0,1 %). En C: el escaneo con admin ve 30,6 GB más, en 81 594 entradas que el
  normal no cuenta.
- El reescaneo refleja un archivo creado (aparece) y otro creado y borrado (no aparece).
- **El escaneo por MFT es más lento que el normal en este equipo** (entre 3 y 6 veces). La MFT no da tamaños, así que
  hay que listar además cada carpeta por su id. No se midió qué parte pesa más. Hoy aporta ver todo y servir de base
  al reescaneo, no velocidad.

# Result review: Spacewise 0.4.1: comandos claros y cifras honestas en las guías

## Review level

- Level: standard
- Judges: result-reviewer-a, result-reviewer-b
- Security reviewer: yes — personal-security-reviewer sobre el diff; un hallazgo bajo (pip sin `-I`), arreglado
- Verdict: conforms (los dos jueces dieron «aprobar con cambios»; todos los cambios pedidos están hechos y verificados)

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | sí | sí | Seed y parser real de PowerShell |
| REQ-002 | sí | sí | `crates/rules/src/model.rs`, `seed.rs` |
| REQ-003 | sí | sí | Prueba nueva: pasos sin «Copiar», solo la línea de PowerShell lo lleva |
| REQ-004 | sí | sí | pip propio con `-I -m pip`; pip con `--user` con arranque autónomo, probado en PowerShell 5 y 7 |
| REQ-005 | sí | sí | `cleanup-flow.test.tsx` |
| REQ-006 | sí | sí | Prueba nueva del orden de las cifras al confirmar |
| REQ-007 a REQ-010 | sí | sí | Pruebas del seed |
| REQ-011 | sí | sí | La cifra del grupo excluye lo retenido; recorrido real |
| REQ-012 | sí | sí | Trabajo en silencio tras el candado ya no se corta; recorrido real |
| REQ-013 | sí | sí | Recorrido real |
| REQ-014 | sí | sí | Desbordamiento medido también con el tamaño de la Papelera; directiva `RecycleBinSize` |
| REQ-015 a REQ-018 | sí | sí | Pruebas y recorrido real |
| REQ-019 | sí | sí | USB fijo ya se clasifica como extraíble (`classify`) |
| REQ-020 | sí | sí | Carga visible y Escape bajo diálogo |
| REQ-021 | sí | sí | Menú en el punto del clic medido en la app real |
| REQ-022 | sí | sí | Comillas inglesas en el seed |
| REQ-023 | sí | sí | `ps_tests` |

## Findings

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| A1 | La línea de pip con `-I` no encuentra un pip instalado con `--user` | sí | — | suspected | Arreglado: arranque con `site.getusersitepackages()`, sin la variable de la app; prueba `the_pip_line_finds_a_pip_installed_with_user` y PowerShell 5/7 reales |
| A2 | El encabezado del grupo contaba lo retenido | sí | — | suspected | Arreglado: `runnable()` en `ChooseScreen.tsx`; prueba ampliada |
| A3 | Sin pruebas de REQ-003 y REQ-006 | sí | — | suspected | Pruebas añadidas |
| A4 | Se ofrecía copiar la línea de una herramienta rechazada | sí | — | suspected | Arreglado: texto `refusedNoCopy` sin «Copiar»; prueba nueva |
| A5 | Comillas españolas en `steps_en` | sí | — | suspected | Arreglado |
| A6 | Comentario de `useToolCheck` inexacto | sí | — | suspected | Corregido |
| A7 | Una herramienta que trabaja en silencio tras el candado se cortaba | sí | — | suspected | Arreglado: actividad del job (CPU y operaciones de E/S); prueba `a_tool_that_got_the_lock_and_works_in_silence_is_not_stopped` |
| H1 | «Borrado para siempre» falso cuando Windows purga lo antiguo | — | sí | suspected | Arreglado: `bin_grew` medido por elemento; pruebas `overflow_tests` y del motor |
| H2 | USB fijo no NTFS sin analizar | — | sí | suspected | Sin cambio: `classify` ya lo trata como extraíble (`volumes.rs:184`) |
| H3 | No se leía la directiva `RecycleBinSize` | — | sí | suspected | Arreglado, con prueba de la proporción |
| H4 | Menú de sistema descolocado con escalas distintas | — | sí | suspected | Arreglado: punto de la ventana en CSS convertido en Rust con el DPI de la ventana; medido en la app real |
| H5 | Escape bajo un diálogo y carga sin indicador en pequeños | — | sí | suspected | Arreglado; `SmallItems.test.tsx` |
| H6 | Doble lectura de la Papelera al recuperar el foco | — | sí | suspected | Arreglado: quitada la escucha duplicada |
| H7 | Constancia del parser real de PowerShell | — | sí | suspected | En `verification.md` |

## Required follow-up

- Ninguno pendiente. Lo que solo puede probar el dueño: un USB físico en FAT/exFAT conectado.

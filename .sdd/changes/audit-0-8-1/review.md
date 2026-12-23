# Result review: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Review level

- Level: deep
- Judges: result-reviewer-A (de la especificación al código), result-reviewer-B (del cambio a la especificación: regresiones y compatibilidad con la 0.8.1)
- Security reviewer: yes — cuatro pasadas de `personal-security-reviewer`: comandos y cierre de la app; actualización, CLI e instalador; reglas y motor de limpieza; y los arreglos de segunda vuelta
- Verdict: los dos jueces, «aprobado con seguimiento», sin hallazgos bloqueantes; todo el seguimiento pedido antes de publicar está hecho

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | sí | sí (código y prueba leídos por el juez A) | Acotado tras medir: en una caché de herramienta, «protegido dentro» cuenta solo protecciones por ubicación. Con un lugar protegido dentro ya al analizar, la limpieza no se ofrece (sin motivo); con una exclusión, queda fuera con su motivo. Declarado en `verification.md` y en guías y notas (A1). |
| REQ-002 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-003 | sí | sí (código y prueba leídos por el juez A) | Un borrado definitivo en el que nada falló cuenta como éxito y dice cuánto se conservó (B1); una fila sin nada que limpiar no se ofrece (B4). |
| REQ-004 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-005 | sí | sí (código y prueba leídos por el juez A) | La medición final va en una sola pasada (A3). |
| REQ-006 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-007 | sí | sí | Una tarea de la 0.8.1 sobre una caché recortada salta las carpetas que ya no conoce hasta guardarla otra vez; dicho en las notas (B2). |
| REQ-008 | sí | sí |  |
| REQ-009 | sí | sí | Una carpeta personal que apunta al perfil entero o a una raíz de unidad da aviso y no protege (B5). |
| REQ-010 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-011 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-012 | sí | sí |  |
| REQ-013 | sí | sí |  |
| REQ-014 | sí | sí |  |
| REQ-015 | sí | sí |  |
| REQ-016 | sí | sí |  |
| REQ-017 | sí | sí |  |
| REQ-018 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-019 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-020 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-021 | sí | sí |  |
| REQ-022 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-023 | sí | sí (código y prueba leídos por el juez A) | La app tolera un marcador que no es texto; el CLI se niega a limpiar con ese fichero (falla hacia no borrar; solo con un fichero editado a mano) (A4). |
| REQ-024 | sí | sí |  |
| REQ-025 | sí | sí |  |
| REQ-026 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-027 | sí | sí |  |
| REQ-028 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-029 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-030 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-031 | sí | sí |  |
| REQ-032 | sí | sí |  |
| REQ-033 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-034 | sí | sí (código y prueba leídos por el juez A) |  |
| REQ-035 | sí | sí |  |
| REQ-036 | sí | sí |  |
| REQ-037 | sí | sí |  |
| REQ-038 | sí | sí |  |
| REQ-039 | sí | sí |  |
| REQ-040 | sí | sí |  |
| REQ-041 | sí | sí |  |
| REQ-042 | sí | sí (código y prueba leídos por el juez A) | La cuenta se hace una vez por grupo abierto y el pie recibe el mismo resultado (A2). |
| REQ-043 | sí | sí |  |
| REQ-044 | sí | sí |  |
| REQ-045 | sí | sí |  |
| REQ-046 | sí | sí |  |
| REQ-047 | sí | sí |  |
| REQ-048 | sí | sí |  |
| REQ-049 | sí | sí |  |
| REQ-050 | sí | sí |  |
| REQ-051 | sí | sí |  |
| REQ-052 | sí | sí |  |
| REQ-053 | sí | sí |  |
| REQ-054 | sí | sí |  |
| REQ-055 | sí | sí |  |
| REQ-056 | sí | sí |  |
| REQ-057 | sí | sí | Medido sobre la app compilada; los jueces no lo reprodujeron. |
| REQ-058 | parcial (versión 0.9.0 en manifiestos) | pendiente | Pendiente de publicar: `skip` en `verification.md` hasta que la release exista. |

## Findings

<!-- Status: confirmed (both judges), suspected (one judge), escalated (judges contradict; the user
decides and the decision goes in Resolution). -->

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| A1 | REQ-001: una caché de herramienta con un lugar protegido dentro ya al analizar no se ofrece y no da motivo; guías y notas prometían el motivo | importante | no lo miró | suspected | Declarado en `verification.md`; guías (cinco idiomas) y `CHANGELOG.md` corregidos: «no se ofrece» |
| A2 | REQ-042: la cuenta de marcadas se hacía dos veces por grupo abierto | menor | no lo miró | suspected | Corregido: `Copies` cuenta una vez y pasa el resultado al pie |
| A3 | REQ-005: la medición final listaba cada carpeta dos veces | menor | no lo miró | suspected | Corregido: `dehydrate::measure` da las dos cifras de una pasada, con prueba |
| A4 | REQ-023: la app tolera un marcador que no es texto y el CLI se niega con ese fichero | menor | no lo miró | suspected | Aceptado: falla hacia no borrar y solo ocurre con un `settings.json` editado a mano; la app lo normaliza al guardar |
| A5 | REQ-012: la prueba del plan arma el candidato a mano | menor | no lo miró | suspected | Aceptado: `seed.rs` comprueba la regla embebida y `plan.rs` el plan |
| B1 | REQ-003: borrar «Archivos temporales» para siempre se enseñaba como fallo aunque fuera bien | no lo miró | importante | suspected | Corregido: `Freed { entries, kept }`; la pantalla dice cuánto se conservó y no ofrece reintentar; pruebas en motor e interfaz |
| B2 | REQ-007: una tarea de la 0.8.1 sobre Teams deja de limpiarlo hasta guardarla otra vez | no lo miró | menor | suspected | Dicho en las notas de la versión; la tarea avisa en cada pasada |
| B3 | REQ-002: el motivo de un duplicado saltado decía «ya no está» también cuando cambió | no lo miró | menor | suspected | Texto corregido en los cinco idiomas |
| B4 | REQ-003: «Archivos temporales» podía salir marcado con 0 B | no lo miró | menor | suspected | Corregido: el filtro de tamaño cero va después de descontar lo reciente |
| B5 | REQ-009: una carpeta personal que apunta al perfil entero lo protegía todo sin avisar | no lo miró | menor | suspected | Corregido: aviso y no protege, como la raíz de unidad |
| B6 | Posible fallo de formato | no lo miró | menor, sin confirmar | suspected | No se reproduce: `pnpm prettier --check .` limpio sobre el árbol final |
| S1–S8 | Tres primeras pasadas de seguridad: carpeta excluida creada tras el análisis; plan viejo durante el recálculo; cierre sin preguntar en nube y Papelera; cancelar la desinstalación borraba las tareas; `data clear` sin bloqueo; fichero en escritura dentro de una carpeta antigua; fichero creado durante el borrado; carpeta personal tras una unión | — | — | confirmed (revisor de seguridad) | Los ocho corregidos con su prueba |
| S9 | Carpeta de herramienta convertida en enlace pasaba la comprobación | — | — | confirmed (revisor de seguridad) | Corregido: una raíz que es un punto de reanálisis no se limpia con la herramienta |
| S10 | `dotnet nuget locals all` y `cargo cache -a` vacían carpetas que nadie comprobaba | — | — | confirmed (revisor de seguridad; medido en esta PC) | Corregido: campo `also_cleans` en el catálogo; se comprueban antes de lanzar, en app y CLI |
| S11 | Uniones internas que la herramienta podría seguir | — | — | confirmed (revisor de seguridad) | Corregido: una unión que sale de la carpeta, o que no se resuelve, para la herramienta. Excepción: los enlaces directos de `projects` del almacén de pnpm, que apuntan a los proyectos que lo usan |
| S12 | Hueco durante el UAC | — | — | confirmed (revisor de seguridad) | Corregido: la comprobación se repite tras abrir el ayudante y antes de cada regla |
| S13 | Un plan guardado del CLI alterado pasaba la comprobación | — | — | confirmed (revisor de seguridad) | Corregido: la ruta de una herramienta debe ser de su regla |
| S14 | El desinstalador podía encontrar el bloqueo ocupado por una tarea | — | — | confirmed (revisor de seguridad) | Corregido: segunda espera tras retirar las tareas; `check-nsis-exec` la exige |

## Required follow-up

- Publicar la 0.9.0 y comprobar sumas, firmas y la portable descargada (REQ-058, T12).
- Para el dueño, fuera de este cambio: probar con UAC real una limpieza de administrador y el desinstalador; desplegar el servicio de informes; pruebas con Narrador.
- Aceptado sin arreglo: A4 y A5.

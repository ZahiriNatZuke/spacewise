# Result review: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Review level

<!-- Level: quick (1 judge), standard (2 judges) or deep (2 judges + security reviewer + compatibility).
Minimum: standard for lite, deep for standard. The diff may raise the level, never lower it.
Judges: the judge names separated by commas or semicolons; their count must reach the level's minimum,
for example "Judges: result-reviewer-1, result-reviewer-2". -->

- Level: deep
- Judges: juez-de-correccion, juez-de-pruebas
- Security reviewer: yes
- Verdict: conforms (tercera vuelta; las dos primeras pidieron cambios, hechos)

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | sí | sí | También `.pnpmfile.cjs/.mjs` para pnpm. |
| REQ-002 | sí | sí | Lista cerrada tras la revisión de seguridad. |
| REQ-003 | sí | sí | La simulación deja fuera lo bloqueado. |
| REQ-004 | sí | sí | Todo lo que sigue en su sitio va primero, con motivo. |
| REQ-005 | sí | sí | Cuenta lo enviado a la Papelera desde Explorar y lo que limpió una herramienta. |
| REQ-006 | sí | sí | Descuenta también lo del ayudante de administrador. |
| REQ-007 | sí | sí | Estado único en la app: no se pierde al cambiar de vista. |
| REQ-008 | sí | sí | Las tareas de la 0.3.0 pierden solo esa regla. |
| REQ-009 | sí | tras publicar | Se comprueba en la release. |
| REQ-010 | sí | sí | |
| REQ-011 | sí | sí | Capturas de la app real. |
| REQ-012 | sí | sí | La juzgó solo la revisión de seguridad; la corrección, con pruebas y pnpm 10 y 11 reales. |

## Findings

<!-- Status: confirmed (both judges), suspected (one judge), escalated (judges contradict; the user
decides and the decision goes in Resolution). -->

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| F1 | Una tarea de la 0.3.0 con carpetas de proyectos invalidaba todas las tareas | - | bloqueante | confirmed | Corregido: la regla retirada se quita al cargar; prueba de migración |
| F2 | Lo omitido o fallido salía sin motivo | importante | importante | confirmed | Corregido: `detail` en el informe y motivos para todos los códigos; prueba |
| F3 | Lo enviado a la Papelera desde Explorar se seguía ofreciendo | importante | - | suspected | Corregido: se casa por ruta igual o contenida; prueba |
| F4 | Sin aviso si solo limpió una herramienta | importante | - | suspected | Corregido: aviso sin cifra; prueba |
| F5 | Lo borrado como administrador no se descontaba | importante | - | suspected | Corregido, con tope en lo que dijo el ayudante; prueba |
| F6 | El indicador de carga se perdía al cambiar de vista o disco | importante | - | suspected | Corregido: estado único; prueba |
| F7 | Con el registro vacío reaparecía lo limpiado | - | importante | suspected | Corregido; prueba |
| F8 | El filtro del `.yarnrc` se saltaba con YAML | - | - | confirmed | Seguridad. Corregido con lista cerrada; pruebas |
| F9 | pnpm ejecuta `.pnpmfile.cjs` de una carpeta superior | - | - | confirmed | Seguridad. Corregido: bloquea a pnpm; prueba |
| F10 | yarn 1 y `global-pnpmfile` leen otros ficheros del perfil | - | - | confirmed | Riesgo residual documentado en el modelo de amenazas: solo los escribe la misma cuenta |
| F12 | Regresiones de los arreglos: el Historial sumaba dos veces la Papelera, el aviso de guardado fallido no se quitaba, la unidad de Google Drive quitada sin constar | media | - | confirmed | Corregidas con pruebas; REQ-010 |
| F13 | Limpiar un almacén de pnpm de otra unidad o formato limpiaba el de C: y liberaba 0 B (visto en la app real) | - | - | confirmed | Corregido: REQ-012 |
| F14 | Un almacén con nombre alterado, o una carpeta que falta y aparece como unión, hacía que pnpm borrara fuera | - | - | confirmed | Seguridad. Corregido: nombres y parejas exactos, carpetas retenidas con un fichero dentro; segunda vuelta: cerrado |
| F15 | Cambio de una subcarpeta del almacén mientras pnpm lo recorre | - | - | confirmed | Riesgo residual 14 del modelo de amenazas, aceptado en la segunda vuelta |
| F11 | Fallos de la 0.3.0 contados como limpiados, Historial con «Otro resultado», barra sin usar la fracción, simulación con bloqueadas | menor | menor | confirmed | Corregidos |

## Required follow-up

- Publicar y comprobar la release (REQ-009).
- El rediseño de los gráficos de Explorar y del flujo de limpieza va en `spacewise-0-4`.

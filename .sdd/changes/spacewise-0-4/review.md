# Result review: Spacewise 0.4: revisión de UX de toda la app

## Review level

<!-- Level: quick (1 judge), standard (2 judges) or deep (2 judges + security reviewer + compatibility).
Minimum: standard for lite, deep for standard. The diff may raise the level, never lower it.
Judges: the judge names separated by commas or semicolons; their count must reach the level's minimum,
for example "Judges: result-reviewer-1, result-reviewer-2". -->

- Level: deep
- Judges: conformidad-1, adversarial-2
- Security reviewer: yes
- Verdict: conforms-with-notes

Los dos jueces y el de seguridad leyeron código, sin ejecutarlo. Sus hallazgos se corrigieron después y se comprobaron con pruebas,
no con otra pasada suya.

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | sí | sí | Lo de administrador no se desmarca al quitar una fila; el Explorador usa la misma selección |
| REQ-002 | sí | sí |  |
| REQ-003 | sí | sí | Enmendado y aprobado por el usuario: lo de administrador va entero |
| REQ-004 | sí | sí |  |
| REQ-005 | sí | sí |  |
| REQ-006 | sí | sí |  |
| REQ-007 | sí | sí |  |
| REQ-008 | sí | sí | La suma es por carpeta, no por fila (aceptado) |
| REQ-009 | sí | sí | También en administrador, con «Detener» |
| REQ-010 | sí | sí | Se mide lo que sale antes de apuntarlo; resultado, Historial y acumulado dicen lo mismo |
| REQ-011 | sí | sí | Sin reintento con otra lista, y lo dice |
| REQ-012 | sí | sí | Probado con dos discos virtuales reales |
| REQ-013 | sí | sí |  |
| REQ-014 | sí | sí |  |
| REQ-015 | sí | sí |  |
| REQ-016 | sí | sí | El recorrido de la app falla si un fotograma en marcha pasa de 50 ms |
| REQ-017 | sí | sí |  |
| REQ-018 | sí | sí | Enmendado y aprobado por el usuario: «N más» sin nombre |
| REQ-019 | sí | sí | Ninguna pieza con nombre baja de 0,1 de croma, con prueba |
| REQ-020 | sí | sí |  |
| REQ-021 | sí | sí | El motor dice las categorías de cada carpeta, también en el último nivel |
| REQ-022 | sí | sí |  |
| REQ-023 | sí | sí |  |
| REQ-024 | sí | sí |  |
| REQ-025 | sí | sí |  |
| REQ-026 | sí | sí |  |
| REQ-027 | sí | sí |  |
| REQ-028 | sí | sí |  |
| REQ-029 | sí | sí |  |
| REQ-030 | no | no | Publicación: espera la orden del usuario |
| REQ-031 | sí | sí |  |

## Findings

<!-- Status: confirmed (both judges), suspected (one judge), escalated (judges contradict; the user
decides and the decision goes in Resolution). Aquí «confirmed» es: comprobado además en el código al corregirlo. -->

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| F1 | «Reintentar» podía limpiar otra carpeta tras cambiar las exclusiones | grave | — | confirmed | El plan lleva la revisión de la lista; con otra no se ofrece ni se lanza. También lo halló el revisor de seguridad |
| F2 | Desmarcar una carpeta de administrador no evitaba que se borrara | grave | — | confirmed | Casilla única por regla y el motor rechaza un encargo incompleto |
| F3 | Ocho defectos medios: «Quitar», Explorar, fila a medias, medida y avance de administrador, brecha del mapa, «hasta», Historial y tamaño de la Papelera | medio | comprobados | confirmed | Corregidos, con prueba |
| F4 | La diferencia entre mapa y disco no salía tras analizar | — | medio-alto | confirmed | El resultado que se mira lleva lo usado del disco |
| F5 | Reintentar una carpeta a medias anunciaba otra vez su tamaño entero | — | medio-alto | confirmed | Se suma lo enviado en cada pasada |
| F6 | Historial y lo ya limpiado contaban la carpeta entera | — | medio | confirmed | Se mide antes de escribir el registro; con más de la mitad dentro, se vuelve a ofrecer |
| F7 | Limpiar como administrador escondía la carpeta del perfil de la misma regla | — | medio-bajo | confirmed | Ese apunte solo vale para las carpetas de administrador |
| F8 | Con el ayudante perdido a medias decía «No se ha borrado nada» | — | medio-bajo | confirmed | Un fallo cuenta como tamaño no conocido |
| F9 | Una limpieza rechazada salía como interrumpida | — | bajo | confirmed | Se distingue por el código de rechazo |
| F10 | «Reintentar» desaparecía sin explicación | — | bajo | confirmed | Una línea dice que la lista cambió |
| F12 | Interfaz, primera pasada: nueve defectos de acabado | revisor de interfaz | — | confirmed | Corregidos |
| F13 | Interfaz, segunda pasada: contraste forzado sin marca de lo elegido, trama repetida, rótulos sobre patrones, limpieza a medias dada por terminada y cuatro menores | revisor de interfaz | — | confirmed | Corregidos; comprobados con prueba y capturas, sin una tercera pasada del revisor |
| F14 | Defectos conocidos que se habían aceptado: la limpieza programada contaba 0 en una carpeta a medias, tirón de 110 ms en la primera animación, dos tonos grises, carpetas mixtas del último nivel y casilla de patrones apagada con contraste forzado | autor | — | confirmed | Corregidos por orden del usuario, con prueba; sin revisión independiente |
| F11 | Explorar podía marcar con una lista vieja | — | sin demostrar | suspected | La lista se suelta y se vuelve a pedir al cambiar la revisión |

### Compatibilidad

- El registro de operaciones de la 0.3 se sigue leyendo: sus carpetas limpiadas por dentro, sin bytes medidos, usan la regla anterior.
- El resumen guardado por la 0.3 vale; sin el dato nuevo, su cifra se enseña con «hasta».

## Required follow-up

- Publicación (T23), cuando el usuario la pida.

## Revisión de seguridad del motor (2026-12-14)

Revisor independiente con contexto limpio, solo lectura, sobre el diff de T1 a T6 y T24. Veredicto inicial: no apto hasta
corregir el hallazgo 1. Sin hallazgos graves. Los cinco se corrigieron el mismo día, con su prueba; el revisor no ha vuelto a
mirar los arreglos (se repasan en T22).

| Hallazgo | Nivel | Arreglo | Prueba |
| --- | --- | --- | --- |
| La Papelera se vaciaba aunque hubiera crecido con el diálogo abierto | Media | El motor recibe las cifras mostradas y, con el mutex tomado, no borra nada si hay más o no se pueden leer | `a_bin_that_grew_since_the_user_was_asked_is_not_emptied`, `a_bin_that_grew_while_the_dialog_was_open_is_not_emptied` |
| El disco se comprobaba antes de una consulta que puede tardar | Baja | Se comprueba otra vez justo antes de vaciar. Queda un hueco mínimo: Windows solo acepta una letra | `a_bin_is_not_emptied_when_the_letter_passed_to_another_disk` |
| Una limpieza contenida podía acabar borrada para siempre sin que su regla lo permita | Baja | La carpeta de fuera pierde el borrado definitivo si algo de dentro no lo admite | `req050_what_is_inside_keeps_its_folder_out_of_the_permanent_delete` |
| Un plan hecho con exclusiones viejas podía guardarse después de anularlos todos | Baja | Contador de generación en `PlanStore`, comprobado con el cerrojo tomado | `a_plan_built_before_the_store_was_cleared_is_not_stored` |
| Una entrada del historial podía ocupar todo el registro | Baja | Tope de 20.000 líneas y 8 MB por entrada; lo que falta se cuenta en `omitted` | `an_entry_too_big_is_cut_and_says_how_many_lines_are_missing` |

Nota del 2026-12-19: la revisión de seguridad la hizo `personal-security-reviewer` en dos pasadas. La publicación (REQ-030) se hizo el 2026-12-14 como v0.4.0. Queda escrito que el Narrador no se llegó a escuchar; el dueño lo acepta al cerrar.

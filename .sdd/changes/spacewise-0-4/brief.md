# Brief: Spacewise 0.4: revisión de UX de toda la app

## Problem

Limpiar cuesta demasiado: la app traslada a la persona sus comprobaciones internas, bloquea sin explicar y promete un espacio
que no se gana. El mapa se lee mal y salta al navegar. La crítica completa está en `ux-critica.md`.

## Desired outcome

Elegir y confirmar en dos pasos, con cifras que se cumplen; un mapa que se puede tocar, leer y recorrer; y pantallas que
contestan primero a lo que trae a la persona.

## In scope

- Toda la app: Limpieza, Explorar, Resumen, Historial, Ajustes, Nube y textos, en una sola versión.

## Out of scope

- Lo que lista `spec.md` en «Non-goals».

## Constraints and risks

- No se relaja ninguna protección del motor ni ninguna confirmación de Windows.
- Los datos de la 0.3.2 (ajustes, permisos, tareas, historial y análisis) se leen sin pérdidas.
- Recorrer la unidad de la nube no puede provocar descargas.

## Open questions

- Ninguna pendiente del usuario. Queda medir la unidad de la nube (T6).

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-13 Original request, verbatim:

  > [2026-12-13, sobre la 0.3.0] Como resumen el paso a paso para limpiar el espacio es un poco burocratico parece que estas haciendo la declaracion de la renta o llenando un formulario de visa, creo que es muy complejo, habria que darle una revisada importante, y luego el boton de continuar se pone deshabilitado, pero casi no lo parece y no da indicios de que es lo que falta. A toda la app habria que hacerle una revision de ui/ux mas de ux que de ui intensa, esta en un buen punto pero hay cosas que chirrian mucho.
  >
  > [2026-12-13, aprobado] Sí, haz eso. Saca la .1 con los fixes eso y luego la .4 con la revisión de UX.
  >
  > [2026-12-13, sobre la vista Explorar, modo anillos, con tres capturas] otra cosa la vista de anillo se ve bastante descuidada, creo que son los mismos descuidos de la otra vista llevados a esta y aqui se agraban, los textos muy grandes, los bordes muy gruesas, los efectos de hover son meramente basicos. hay elementos rotos en los graficos una vez nevagas, las transiciones entre uno y otro son terribles. el efecto de focus u outline es terrible en todos los casos, el diseño de colores chirria mucho en el modo anillos, en fin se ve como algo primitivo, creo que se debe tomar ejemplo de librerias e implementaciones similares de este tipo de graficos interactivos, donde la ui/ux es mu importante y ahora mismo no da ni el aprobado.
- 2026-12-13: el usuario pregunta «como carajo se hace para poder analizar la unidad de google drive?». La unidad
  virtual sale en la lista como un disco más y no se entiende que no se analiza. Propuesto: apartarla como «Nube», decir
  ahí cuánto ocupa en este equipo, enlazar al almacenamiento del proveedor y estudiar un mapa solo con nombres y
  tamaños, sin abrir ficheros (no debe provocar descargas).
- 2026-12-13: el usuario aplaza la 0.4 («dejamos la 0.4.0 para mas tarde»). Hecho: `ux-critica.md` (20 hallazgos; el
  primero ya corregido en el PR 18) y `referencias-graficos.md`. Falta: maquetas del flujo de limpieza y de los anillos,
  que el usuario las apruebe, y después spec y plan. No se ha programado nada de la 0.4.
- 2026-12-14: se retoma la 0.4. Rama al día con `main` (0.3.2). Hechas las maquetas interactivas, con datos inventados:
  `design/mockups/v04/limpieza.html` y `design/mockups/v04/anillos.html`. Falta que el usuario las apruebe y decida si un
  clic en un arco selecciona o entra (la crítica y las referencias no coinciden; la maqueta deja probar las dos).
  Después, spec y plan. Sin maqueta todavía: mosaico, Resumen, Historial, Ajustes y la unidad de nube.
- 2026-12-14, decisiones del usuario: las dos maquetas están aprobadas; en el mapa un clic selecciona y el doble clic
  entra; la 0.4 sale con toda la revisión, sin partirla en dos versiones.
- 2026-12-14: escritos `research.md`, `spec.md` (30 requisitos) y `plan.md` (23 tareas, 5 PR). Maquetas del mosaico (en
  `anillos.html`) y de Resumen, Historial, Ajustes y Nube (`pantallas.html`). Falta: revisión del plan, visto bueno del
  usuario a la especificación y a estas pantallas, y aprobar las puertas `spec` y `plan`.
- 2026-12-14: revisión independiente del plan con veredicto «revisar»: 4 hallazgos bloqueantes, 7 importantes y 3 menores.
  Todos incorporados a `spec.md` (REQ-031 nuevo) y `plan.md` (T24 y T25 nuevas). Falta una segunda pasada del revisor.
- 2026-12-14, aprobado por el usuario («me parece bien todo»): las pantallas de `pantallas.html`, el mosaico y cuatro cambios
  de comportamiento: la Papelera se vacía solo en el disco elegido, el espacio ganado se mide, se puede ver la lista de archivos y
  el mapa de Google Drive depende de que la medida no provoque descargas. Se empieza por el motor.
- 2026-12-14: segunda pasada del revisor: aprobado con cuatro correcciones de texto, ya aplicadas. Se programa T24 la primera.
- 2026-12-14: motor programado (T1 a T6 y T24), sin commit. La medida de Google Drive sale limpia, así que el mapa se ofrece
  (`verification.md`). Falta del motor: la prueba real de la Papelera con dos discos virtuales, que pide administrador, y la
  revisión de seguridad independiente (T25).
- 2026-12-14: programada toda la interfaz (T7 a T20), sin commit: Limpieza, Resumen, Explorar, Historial, Ajustes, Programar y Nube.
  607 pruebas y 17 recorridos en verde. Falta: app instalada (T21), auditoría (T22), Papelera real con dos discos (T2) y publicar (T23).
- 2026-12-14: revisión cerrada (dos jueces, seguridad y dos pasadas de interfaz) y todo lo hallado, corregido. El usuario aprueba que
  lo de administrador vaya entero y que «N más» no lleve nombre. Papelera probada con dos discos virtuales. Falta, cuando el usuario lo
  pida: publicación (T23).
- 2026-12-14: por orden del usuario no queda ningún defecto conocido aceptado: se corrigen la cuenta de la limpieza programada, el tirón
  de la primera animación, los tonos grises, las carpetas mixtas y la casilla de patrones.
- 2026-12-19: cierre del registro. La 0.4.0 se publicó el 2026-12-14 16:35 (hora de Uruguay) con el flujo de publicación en verde (run 49372284173): instalador, portable, firmas, sumas y SBOM. La revisión de interfaz y de seguridad quedó cerrada el 2026-12-14 (`review.md`). Excepción que queda escrita: el Narrador no se llegó a escuchar; los papeles y nombres accesibles se comprueban por programa en el recorrido de la app compilada.

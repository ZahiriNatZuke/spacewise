# Brief: Spacewise 0.4: revisión de UX de toda la app

## Problem

TBD

## Desired outcome

TBD

## In scope

- TBD

## Out of scope

- TBD

## Constraints and risks

- Record known technical, security, compatibility, and delivery constraints.

## Open questions

- Resolve questions that materially change the specification before implementation.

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

# Brief: In-app help, guided tour and three more languages (0.7.0)

## Problem

La guía solo se lee en GitHub (sin internet no hay ayuda), la bienvenida no enseña la app, solo hay dos idiomas, y de la
0.6 quedaron pendientes: la ventana abre siempre igual, sin mirar la pantalla ni recordar dónde estaba.

## Desired outcome

Ayuda y recorrido dentro de la app, cinco idiomas completos y los pendientes de la 0.6 que son de código, cerrados.

## In scope

- Panel lateral de ayuda, recorrido con driver.js, portugués de Brasil, francés e italiano en interfaz, motor y guía.
- Ventana: tamaño que cabe en la pantalla, centrada, y que recuerda tamaño y posición. Texto de Windows al 150 y 200 %.

## Out of scope

- Publicar, etiquetar, commit o push sin que el dueño lo pida.
- Canal de soporte propio (el dueño decide seguir con GitHub, 2026-12-20); firma de Windows; Microsoft Store; nombre.
- Partir ficheros grandes (tras la 1.0) y virtualizar listas (solo si se mide lentitud).
- Narrador y Windows 10: pruebas manuales del dueño.

## Constraints and risks

- La política de contenido (`style-src 'self'`) no se afloja: driver.js 1.14.0 usa CSSOM e `innerHTML` con textos propios.
- Un idioma nuevo guardado en `settings.json` no lo conoce una 0.6: al volver atrás, esa versión rechaza los ajustes.

## Open questions

- Ninguna. Maqueta aprobada el 2026-12-20 (`design/APPROVED`).

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-20 Original request, verbatim:

  > Hagamos toda la implementación. 1. Para tener la aplicación con la ayuda internamente. 2. Todo el workflow, el tour inicial de la aplicación que cubra todas las funcionalidades principales con https://driverjs.com/. 3. Aumentarle los idiomas a la interfaz: portugués, francés e italiano, tomando como base inglés, y luego una revisión al detalle de si una traducción literal rompe el contexto o el objetivo de la aplicación. Para sacar una 0.7.
- L2 2026-12-20 Segundo mensaje del dueño: incluir también lo que quedó pendiente de la 0.6 (usabilidad, accesibilidad,
  tamaño y posición de la ventana, y lo demás del informe). Decide: ayuda en panel lateral; maqueta aprobada; el soporte
  sigue solo en GitHub.
- L3 2026-12-20 Tercer mensaje del dueño: primero el guion paso a paso de cada funcionalidad y qué elemento se enfoca en
  cada clic; comprobar recorrido y ayuda en ventana, pantalla completa y varias resoluciones. Guion en
  `design/tour-script.md`; se decide usar datos de ejemplo para que todos los elementos existan sin tocar archivos.

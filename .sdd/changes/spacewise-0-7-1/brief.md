# Brief: Spacewise 0.7.1: texto de la interfaz sin selección, salvo lo que se copia

## Problem

En la app se puede seleccionar cualquier texto de la interfaz (títulos, botones, avisos) y el
cursor cambia al de texto encima de ellos, como en una página web. En una app de escritorio eso
desentona y confunde.

## Desired outcome

Ver spec.md.

## In scope

- Regla global de selección y cursor; lista cerrada de textos que sí se seleccionan; botón para
  copiar la ruta en el detalle del mapa.

## Out of scope

- Cambios en lo que muestra cada pantalla, en el motor o en las reglas.

## Log

- L1 2026-12-21 Original request, verbatim (fragmento):

  > la aplicación permite seleccionar el texto de la interfaz y muchas veces te pone el cursor, el tipo
  > del cursor te lo pone como el de texto. […] El por defecto es que en ninguna parte de la aplicación
  > se puede seleccionar el texto de la interfaz y de luego ver de toda la interfaz qué textos se puede
  > permitir […] seleccionar y luego si aplica implementar la opción de copy […] con este ajuste
  > sacaríamos la próxima versión, sería un fix.
- L2 2026-12-21 El dueño aprobó spec y plan en sesión (lista de copiables y «Copiar ruta»).
- L3 2026-12-21 «si dale con todo»: commit, PR y publicación de 0.7.1.

# Brief: Spacewise 0.8.0: qué ha cambiado el disco, en Resumen

## Problem

Quien abre Spacewise a diario lo hace para ver qué ha cambiado en el disco, y ese dato está al final
de Historial: hay que analizar en Resumen e ir a otra pantalla a buscarlo.

## Desired outcome

Al acabar un análisis, Resumen enseña qué carpetas crecieron o menguaron desde el anterior.

## In scope

- Mover el bloque «Qué ha cambiado» de Historial a Resumen, guías, pruebas y versión 0.8.0.
- Salen también los dos arreglos que esperaban en `Unreleased` (PR #41).

## Out of scope

- El gráfico «Cuánto se ha llenado» y las limpiezas siguen en Historial.
- Cambios en el motor o en lo que se guarda.

## Constraints and risks

- El extracto se escribe después de avisar del fin del análisis: Resumen no puede enseñar la comparación anterior como si fuera la nueva.

## Open questions

- Ninguna.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-22 Original request, verbatim:

  > [Feedback de un probador, mensaje de voz del 2026-12-21] yo diario las abro solamente para mirar qué ha cambiado el disco, en la parte del historial donde pone lo que ha cambiado el disco [...] eso que está en el historial, al final, lo que dice que ha cambiado desde el análisis, yo lo pasaría para el resumen, porque yo lo veo bastante importante. [Dueño del proyecto] con este feedback cerraríamos los cambios necesarios para sacar la versión 0.8 [...] nada que se haya identificado se deja sin resolver antes de la versión nueva.

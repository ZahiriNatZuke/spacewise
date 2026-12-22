# Specification: Spacewise 0.8.0: qué ha cambiado el disco, en Resumen

## Summary

El bloque «Qué ha cambiado» se ve en Resumen, bajo lo que se puede liberar y la Papelera, y deja de
estar en Historial.

## Requirements

- **REQ-001** — Con dos análisis o más de un disco, Resumen enseña las carpetas que más crecieron y menguaron en ese disco, y cada una que siga en el análisis cargado se abre en el mapa.
  - Request: «eso que está en el historial, al final, lo que dice que ha cambiado desde el análisis, yo lo pasaría para el resumen»
  - Verify: test src/features/history/disk-changes.test.tsx, src/app/navigation.test.tsx, e2e/disk-changes.spec.ts
- **REQ-002** — Historial ya no enseña ese bloque y conserva el gráfico y las limpiezas.
  - Request: «yo lo pasaría para el resumen»
  - Verify: test src/features/history/usage-history.test.tsx, e2e/disk-changes.spec.ts
- **REQ-003** — Lo que se enseña es siempre la comparación del análisis que está a la vista; mientras el nuevo se guarda, no sale la anterior.
  - Request: derived: el extracto se escribe después del aviso de fin y se vería un dato viejo
  - Verify: test src/features/history/disk-changes.test.tsx
- **REQ-004** — «Desde el análisis del…» lleva fecha y hora.
  - Request: derived: «se abre diario dos o tres veces»; con solo el día no se sabe cuál fue el anterior
  - Verify: test src/features/history/disk-changes.test.tsx
- **REQ-005** — La versión es 0.8.0 en todos los manifiestos, y el CHANGELOG y las cinco guías cuentan el cambio.
  - Request: «con este feedback cerraríamos los cambios necesarios para sacar la versión 0.8»
  - Verify: cmd node scripts/check-exact-versions.mjs y pruebas de estructura de las guías

## Acceptance scenarios

### Scenario: dos análisis del mismo disco

- **Given** un disco ya analizado antes
- **When** acaba otro análisis
- **Then** Resumen enseña qué carpetas crecieron o menguaron y desde cuándo, sin ir a Historial

## Edge cases and failure behavior

- Un solo análisis: avisa de que con el segundo se verá.
- Nada cambió, o el historial no se puede leer: lo dice.
- Mapa de otro análisis: rutas sin enlace.

## Non-functional requirements

- Tema claro y oscuro, ventana pequeña, teclado y cinco idiomas. Sin IPC ni datos nuevos.

## Non-goals

- Diario de ficheros creados y borrados; elegir con qué análisis comparar.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

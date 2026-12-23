# Handoff: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Current state

- SDD status: closed
- Last completed gate: memory
- Current revision: v0.9.0 (37e1db7)

## What changed

- Revisión completa de la 0.8.1 con 65 hallazgos y sus arreglos: herramientas que respetan las exclusiones y comprueban en disco todo lo que vacían, temporales que conservan lo de las últimas 24 horas, duplicados que comprueban otra vez la copia que se queda, ajustes que sobreviven a un marcador roto, actualización que comprueba la versión que instala, cierre de ventana que pregunta, y una pasada de foco y lectores de pantalla.
- Cuatro revisiones de seguridad independientes y dos jueces de conformidad sobre los arreglos; lo que señalaron entró antes de publicar.
- Guiones nuevos sobre la app compilada: `e2e/installed/audit.mjs` (medición y accesibilidad) y `e2e/installed/close.mjs` (cierre con y sin limpieza en curso).

## Decisions

- Ver `projects/spacewise/overview.md` del vault, decisiones del 2026-12-23.

## Next action

- Ninguna para este cambio. Queda para el dueño, fuera de él: probar con UAC real una limpieza de administrador y el desinstalador, desplegar el servicio de informes y probar con Narrador.

## Memory

- Canonical note: projects/spacewise/overview.md
- Indexes updated: memoria del proyecto (la hora se lee del reloj; una pregunta no es un encargo; encargos largos entregan por partes)

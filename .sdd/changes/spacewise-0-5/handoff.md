# Handoff: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Current state

- SDD status: closed.
- Last completed gate: memory.
- Current revision: `34806f7` en `main` (PR #25), publicada como `v0.5.0`. Absorbe el PR #24.

## What changed

- Todo lo de `CHANGELOG.md` para la 0.5.0, y el servicio `services/reports`, ya desplegado en Cloudflare como
  `spacewise-reports` y probado hasta GitHub (asunto #26, cerrado).

## Decisions

- El token vive solo en el servicio. Si falta o caduca, responde 503 y la app reintenta una vez y borra el informe.
- Cambiarlo no pide otra versión de la app: la dirección ya va compilada desde la variable `SPACEWISE_REPORTS_URL`.
- El permiso de los informes solo lo cambian sus propias órdenes, nunca `set_settings`.

## Next action

- Nada pendiente. El servicio no reabre asuntos cerrados: un fallo que se repite tras cerrarlo solo suma en el mismo asunto.

## Memory

- Canonical note: `projects/spacewise/overview.md` en el vault, decisiones del 2026-12-18.
- Indexes updated: el puntero de `MEMORY.md` ya lleva a esa nota.

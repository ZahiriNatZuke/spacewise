# Handoff: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Current state

- SDD status: listo para publicar
- Last completed gate: conformance
- Current revision: PR 17, rama `fix/0.3.1-cleanup-honesty`

## What changed

- Las herramientas se limpian o dicen por qué no; lo limpiado no se vuelve a ofrecer; cada almacén de pnpm lo limpia
  su pnpm; gráficos de Explorar a tamaño real; la unidad de Google Drive no sale en la lista.

## Decisions

- Cada herramienta solo mira los ficheros que lee; el `.yarnrc` del perfil, con lista cerrada.
- `--store-dir` solo con `v3`, `v10` o `v11` y el pnpm que lee ese formato; nunca un pnpm de versión desconocida.
- Las carpetas de proyectos son «Revisar» y no entran en limpiezas programadas.
- La app de prueba se abre con `e2e/installed/launch-hidden.ps1`, nunca delante del usuario.

## Next action

- Publicar la 0.3.1, comprobar lo publicado y seguir con `spacewise-0-4`.

## Memory

- Canonical note: `projects/spacewise/overview.md`
- Indexes updated: `MEMORY.md` del proyecto

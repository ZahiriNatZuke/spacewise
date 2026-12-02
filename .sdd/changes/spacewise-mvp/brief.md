# Brief: Spacewise: analizador y limpiador de disco para Windows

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
- Comandos pesados (tests, builds, `tsc`, installs, navegador headless) de uno en uno en toda la máquina con
  `bash ~/.claude/scripts/pesado.sh <comando>`; `jest`/`vitest` con `--maxWorkers=2`. (Antes estaba en
  `.sdd/project.json` como `heavyCommandWrapper`, clave que el harness no admite.)

## Open questions

- Resolve questions that materially change the specification before implementation.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-02 Original request, verbatim:

  > Desarrollar una app con una muy buena UI para analizar y limpiar el espacio de los discos (archivos temporales y basura que se acumulan), con gráficos de en qué se usa exactamente cada cosa, similar a como lo grafica macOS (referencia, no copia). Estudio del estado del arte: funcionalidades, seguridad imprescindible, quejas y sugerencias de usuarios. Funcionamiento inicial de limpieza: replicar la limpieza hecha hace meses (revisar C: principalmente y luego D:, en general todos los discos conectados). Ojo con el algoritmo de recorrido del árbol de directorios: partiendo de la raíz, un directorio que pesa poco se descarta porque no aporta. Cuidado con directorios sensibles. Proyecto con nombre en inglés, implementación en inglés, documentación y UI en español e inglés. La app debería ir firmada cuando se genere el instalador, por seguridad.

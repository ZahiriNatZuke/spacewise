# Verification: Spacewise: analizador y limpiador de disco para Windows

## Environment

- Revision:
- Relevant runtime and tool versions:

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | TBD | TBD | TBD |

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| TBD | TBD | TBD | TBD |

## Quality checks

- [ ] Project-native tests pass.
- [ ] Lint, formatting, type checking, and build checks pass where applicable.
- [ ] Secret scanning passes.
- [ ] No unrelated changes are present.

## Puerta de rendimiento (T9)

Máquina de referencia, binario release de `c31fb78`, `spacewise-cli bench <unidad>` con `pesado.sh` y la máquina
tranquila (2026-12-02, 14:50 hora de Uruguay). Caché caliente salvo la 1.ª pasada de C:; la fría tras reiniciar se
repite en T39. C: tiene hoy 6,98 M entradas (la referencia de REQ-040 decía 3,6-4,8 M).

| Unidad | Pasada | Entradas | Total | Pico de memoria | Árbol | Primer progreso | Denegados |
| --- | --- | --- | --- | --- | --- | --- | --- |
| C: | 1 (tibia) | 6 980 502 | 79,1 s | 1 218 MiB | 510 MiB | 4 ms | 143 |
| C: | 2 | 6 980 528 | 14,0 s | 1 197 MiB | 510 MiB | 3 ms | 143 |
| C: | 3 | 6 980 534 | 13,8 s | 1 211 MiB | 510 MiB | 3 ms | 143 |
| D: | 1 | 1 216 713 | 2,4 s | 302 MiB | 167 MiB | 3 ms | 8 |
| D: | 2 | 1 216 713 | 1,4 s | 305 MiB | 167 MiB | 2 ms | 8 |
| D: | 3 | 1 216 713 | 1,5 s | 309 MiB | 167 MiB | 2 ms | 8 |

- REQ-040 (C: < 2 min en caliente): **pasa**, mediana 14,0 s.
- REQ-043 (D: < 2 min): **pasa** en caliente, mediana 1,5 s; la fría, en T39.
- REQ-042 (primer progreso < 3 s): **pasa**, 3 ms.
- REQ-041 (pico < 1 GB): **falla** en C:, mediana 1 211 MiB. El exceso viene de la construcción del árbol, cuando
  conviven la lista plana del recorrido y el árbol; en curso la reducción (nombres en una arena compartida desde el
  recorrido). Se vuelve a medir tras el cambio.

## Deviations and residual risk

- Record skipped checks, known limitations, and why the evidence is still sufficient or not.

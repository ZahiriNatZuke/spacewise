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

Tras la reducción de memoria (nombres en una arena compartida, `RawEntry` de 72 B, árbol construido en el sitio),
misma máquina, 2026-12-02 15:20 hora de Uruguay:

| Unidad | Pasada | Entradas | Total | Pico de memoria | Árbol | Primer progreso |
| --- | --- | --- | --- | --- | --- | --- |
| C: | 1 | 6 980 858 | 14,3 s | 865 MiB | 510 MiB | 3 ms |
| C: | 2 | 6 980 857 | 13,4 s | 854 MiB | 510 MiB | 3 ms |
| C: | 3 | 6 980 856 | 13,3 s | 1 066 MiB | 510 MiB | 3 ms |
| D: | 1 | 1 220 613 | 1,3 s | 229 MiB | 167 MiB | 2 ms |

- REQ-041: la mediana (865 MiB) **pasa**, pero una pasada de tres supera 1 GB. Probable causa: la duplicación de
  capacidad del `Vec` de entradas durante el recorrido (copia transitoria). Se trocea la lista para quitar ese pico.

Tras trocear la lista de entradas en bloques fijos (sin copia al crecer) y consumirla bloque a bloque al construir
el árbol, 2026-12-02 15:40 hora de Uruguay:

| Unidad | Pasada | Entradas | Total | Pico de memoria | Árbol | Primer progreso |
| --- | --- | --- | --- | --- | --- | --- |
| C: | 1 | 6 983 188 | 13,9 s | 817 MiB | 510 MiB | 7 ms |
| C: | 2 | 6 983 188 | 13,1 s | 817 MiB | 510 MiB | 3 ms |
| C: | 3 | 6 983 188 | 13,4 s | 818 MiB | 510 MiB | 3 ms |

- REQ-041: **pasa** en las tres pasadas (máximo 818 MiB < 1 GB; WebView2 se mide en la UI).
- **Puerta T9 resuelta**: tiempos y memoria dentro de meta sin el fallback `NtQueryDirectoryFile`. Pendiente solo la
  pasada en frío tras reiniciar (C: < 5 min, D: < 2 min), que se repite en T39.

## Comprobaciones manuales

- 2026-12-02 15:27 (hora de Uruguay), REQ-067: el usuario lanzó `spacewise-cli.exe scan <carpeta> --top 3` desde una
  terminal, sin redirección, con el binario de subsistema `windows` del commit `02ec34c`; imprimió el JSON completo
  (60 110 entradas, `target` 12,8 GB como hijo mayor). `AttachConsole(ATTACH_PARENT_PROCESS)` funciona.

## Deviations and residual risk

- **Entorno (2026-12-02):** en esta máquina, tras `cargo test -p spacewise-cli` el ejecutable
  `target\debug\spacewise-cli.exe` recién enlazado queda sin poder leerse ni ejecutarse («Acceso denegado», os
  error 5), así que fallan los tests de integración que lo lanzan (`bench`, `clean_cli`, `scan_tasks`). Con
  `cargo build` no pasa, y ejecutados directamente desde `target\debuguild\spacewise-cli\<hash>\out\` los 10
  pasan. Mismo síntoma que el `cargo install cargo-deny` fallido (script de build recién enlazado). **Confirmado
  por el usuario (2026-12-02): Kaspersky borraba y bloqueaba artefactos del build.** Remedio: exclusión de
  `D:\Projects\spacewise	arget` en Kaspersky. Riesgo para la release: la heurística de un antivirus puede marcar
  también los binarios publicados; la firma de código (pendiente de decidir) y comprobarlos con antivirus antes de
  publicar entran en T35/T39.

- Record skipped checks, known limitations, and why the evidence is still sufficient or not.

## T24 — sin probar hasta la primera release

El updater (T24) no se puede probar del todo hasta que exista una release publicada. Quedan pendientes estos puntos:

- La petición real a `latest.json` contra el endpoint publicado.
- El rechazo de un paquete con un byte alterado (firma minisign no válida → instalación bloqueada).
- La instalación con `installMode: passive`.
- Comprobar con `netstat` que con el interruptor de actualizaciones apagado no hay ninguna conexión.
- Pasar gitleaks para confirmar que la clave privada del updater no está en el repo.
- Activar `bundle.createUpdaterArtifacts` al activar el bundle.
- Subir la clave privada como secreto cifrado del repo cuando haya remoto.

## T28 — base de la UI (2026-12-02 21:44, hora de Uruguay)

- `pnpm typecheck` y `vitest run` (102 tests, incluidos cambio de idioma, `1,5 GB` frente a `1.5 GB`, `prefers-color-scheme`, `prefers-reduced-motion`, teclado y `untrusted-text` con `<img src=x onerror=alert(1)>`, `{{7*7}}`, `${x}`, U+202E y `\u0007`) en verde; `check-i18n-keys` y `check-exact-versions` en verde; prettier en verde sobre lo tocado.
- Las reglas de ESLint nuevas (cadenas literales en JSX, colores literales, `innerHTML`/`insertAdjacentHTML`, `react/no-danger`) se comprobaron con un fichero de prueba que las dispara todas.
- Fuera de T28 y sin tocar: `pnpm lint` falla en `scripts/known-tools/verify-shasums.mjs` (`preserve-caught-error`) y `prettier --check` marca `src/ipc/mock.ts` y `src/ipc/types.ts`.
- Pendiente: el criterio de «arranca en el mock con los dos temas» se cubre con tests de jsdom; no se miró en un navegador real. El umbral relativo de «otros» no es de T28 (queda para T29).

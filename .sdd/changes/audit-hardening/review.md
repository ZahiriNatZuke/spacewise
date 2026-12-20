# Result review: Close the findings of the 0.5.3 audit (security, robustness, usability)

## Review level

<!-- Level: quick (1 judge), standard (2 judges) or deep (2 judges + security reviewer + compatibility).
Minimum: standard for lite, deep for standard. The diff may raise the level, never lower it.
Judges: the judge names separated by commas or semicolons; their count must reach the level's minimum,
for example "Judges: result-reviewer-1, result-reviewer-2". -->

- Level: deep
- Judges: conformidad-1, adversarial-2
- Security reviewer: yes
- Verdict: conforms-with-notes

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | yes | yes | El flujo nuevo corre por primera vez al etiquetar la 0.6.0 |
| REQ-002 | yes | yes | Motivo también en Limpieza (F-01) |
| REQ-003 | yes | yes |  |
| REQ-004 | yes | yes |  |
| REQ-005 | yes | yes |  |
| REQ-006 | yes | yes | Solo corre en GitHub, tras entrar en `main` |
| REQ-007 | yes | yes |  |
| REQ-008 | yes | yes |  |
| REQ-009 | yes | yes |  |
| REQ-010 | yes | yes | Prueba del tope de memoria añadida (F-02) |
| REQ-011 | yes | yes | Recorrido sobre la app compilada, en esta PC; el flujo solo corre en GitHub |
| REQ-012 | yes | yes | Recorrido ampliado a Programar, Duplicados y Acerca de (F-03) |
| REQ-013 | yes | yes | Maqueta aprobada por el dueño el 2026-12-19 |
| REQ-014 | yes | yes | Segunda propuesta, aprobada por el dueño el 2026-12-20 |
| REQ-015 | yes | yes |  |
| REQ-016 | yes | yes |  |
| REQ-017 | yes | yes |  |
| REQ-018 | yes | yes |  |

## Findings

<!-- Status: confirmed (both judges), suspected (one judge), escalated (judges contradict; the user
decides and the decision goes in Resolution). -->

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| F-01 | Limpieza no explicaba por qué no se ofrece lo que pide administrador desde una carpeta abierta | minor | - | confirmed | Corregido con prueba en `cleanup-flow.test.tsx` |
| F-02 | Ninguna prueba ejercía el tope de memoria al cargar un análisis guardado alterado | minor | - | confirmed | Añadida `crates/scanner/tests/load_limits.rs`: 1.040 cabeceras falsas, 1 MB como mucho |
| F-03 | El recorrido de tamaños no cubría Programar, Duplicados ni Acerca de, ni recortes laterales | minor | - | confirmed | Ampliado en `e2e/layout.spec.ts` |
| F-04 | La regla del job de firma dejaba pasar `cargo fetch`, `npm`, `yarn`, `git clone`, `python`, `secrets: inherit` | minor | - | confirmed | Regla ampliada (también lo pidió el revisor de seguridad) |
| F-05 | `pnpm audit` solo fallaba desde nivel moderado | minor | - | confirmed | Pasa a `--audit-level=low` |
| F-06 | Un fallo de unidad al guardar el análisis no lleva motivo propio | minor | - | confirmed | Aceptado: el destino es la carpeta de datos, no el disco analizado; sale «no se pudo guardar» |
| F-07 | Carrera entre juzgar el ayudante y lanzarlo (seguridad, menor) | - | - | confirmed | Corregido: el fichero queda retenido y se juzga otra vez; pruebas en `launch.rs`. El lanzamiento con UAC real lo prueba el dueño |
| F-08 | La clave de firma es un secreto del repositorio, no de un entorno protegido (seguridad, menor) | - | - | confirmed | Del dueño: GitHub no deja leer un secreto ya guardado; se hace al volver a pegar la clave |
| F-09 | La bienvenida podía reaparecer si el guardado fallaba, y parpadear al arrancar | - | minor | confirmed | Corregido: cerrada para toda la sesión, sin bienvenida con ajustes de solo lectura, y nada se pinta hasta saberlo |
| F-10 | El registro de cambios callaba el formato nuevo de ajustes y el cambio de la portable | - | minor | confirmed | Añadido el apartado «Changed» |

## Required follow-up

- El dueño prueba una vez «Analizar como administrador» en la 0.6.0 instalada (F-07).
- El dueño mueve la clave de firma a un entorno protegido cuando quiera (F-08).
- Comprobar el primer paso real de los flujos `release`, `weekly` y `journey` en GitHub.

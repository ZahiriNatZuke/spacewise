# Brief: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Problem

La 0.8.1 no se había revisado entera desde la 0.5.3. El dueño pide una revisión exhaustiva de interfaz, funcionamiento,
rendimiento, seguridad y accesibilidad, del motor en Rust y de la interfaz, y arreglar todo lo que salga.

## Desired outcome

Todos los hallazgos confirmados de la revisión cerrados en el código, cada uno con su prueba, y una versión nueva
publicada (0.9.0) con sus sumas y firmas comprobadas.

## In scope

- Los 65 hallazgos de `findings/*.md` (4 altos, 31 medios, 30 bajos) y lo medido sobre la app real (cifras en `research.md`).
- La herramienta de medición `e2e/installed/audit.mjs`.
- Documentos y textos en los cinco idiomas que la revisión encontró falsos o desfasados.
- Publicar la versión.

## Out of scope

- Lo ya decidido por el dueño (lista en `review-brief.md`): firma Authenticode de producción, Store, nombre, partir ficheros grandes, virtualizar listas.
- Las «Dudas» de cada entrega que no se puedan confirmar sin UAC real, Narrador u otra PC: quedan anotadas para el dueño.
- Repartir el paquete de arranque por idioma: medido, la interfaz carga en 187 ms y no se nota.

## Constraints and risks

- Sin dependencias nuevas. Código en inglés; textos en los cinco catálogos.
- Cambios en qué se borra (temporales, Steam, tres reglas de caché): siempre hacia borrar menos, nunca más.
- El desinstalador con la casilla de borrar datos no se puede probar en esta PC: borraría los datos reales del dueño.
- Desplegar el Worker de informes necesita la sesión de Cloudflare del dueño.

## Open questions

- Ninguna que bloquee. Decisiones tomadas por defecto y avisadas al dueño en el resumen: límite de 24 h en temporales, Steam solo sin manifiesto, reglas de caché recortadas, versión 0.9.0.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-23 Original request, verbatim:

  > Bien, la idea es hacer una revisión exhaustiva en cuanto a interfaz, en cuanto a funcionalidad, en cuanto a rendimiento y seguridad y accesibilidad de la aplicación, tanto en la parte del motor en Rust como de la interfaz. Y cuando tengamos eso, me haces un resumen y automáticamente te pones a solucionar todo lo que hayas encontrado para liberar una nueva versión.
- 2026-12-23: revisión hecha (nueve revisores de solo lectura más medición sobre la portable publicada). La sesión se cerró una vez a mitad; los revisores se reanudaron sin pérdida. Spec y plan escritos. Queda: revisión del plan, implementar por paquetes, verificar, publicar.
- 2026-12-23 (09:10, hora de Uruguay): plan aprobado tras dos pasadas del juez (diez correcciones). T0 hecho y guardado en `797d8fc` (contrato Rust-TypeScript, `local_data.rs`, textos). En marcha siete implementadores en el mismo árbol: T1, T3, T5, T7, T8, T9 y T10 (claves de progreso `audit-t<n>`). Esperan su carril: T2 (tras T1), T4 (tras T3) y T6 (tras T5 y T4). Si la sesión se corta: mirar `git status`, los informes de cada agente y `~/.claude/lookout/progress/audit-t*.jsonl`, reanudar los que no entregaron y lanzar los que esperan. Después: T11 (batería completa, recorrido y medición sobre la app compilada) y T12 (0.9.0).
- 2026-12-23 (10:16, hora de Uruguay): entregados y guardados T0, T1, T3, T4, T5, T6, T7, T8, T9 y T10, cada uno en su commit. Interfaz completa en verde (vitest 919, tsc, eslint, prettier, catálogos, Playwright 101 de 101). En marcha: T2 y dos revisores de seguridad (comandos y cierre; actualización, CLI e instalador). Queda: revisión de seguridad de reglas y limpieza tras T2, batería de Rust completa, compilar la app, recorrido y medición sobre `target/release`, cerrar con y sin limpieza en la app compilada, jueces de conformidad, versión 0.9.0 y publicación. Notas de la versión ya redactadas en `CHANGELOG.md` (`[Unreleased]`).
- 2026-12-23 (10:22, hora de Uruguay): corte por límite de uso. Guardados T0 a T10, incluido T2 y el orden del desinstalador. Parados a mitad, con cambios SIN commit en el árbol: la comprobación en disco de exclusiones antes de lanzar una herramienta (`crates/cleaner/src/kept_inside.rs` nuevo, agente de T5, clave `audit-t5-2`) y el bloqueo de `data clear` (`crates/cli/src/data.rs` y `main.rs`, agente de T4, clave `audit-t4-2`; las pruebas del CLI no compilan en `data.rs:169` y `:183`). Reanudar los dos con SendMessage. Después: revisión de seguridad de reglas y limpieza, batería de Rust, app compilada, jueces, 0.9.0.
- 2026-12-23 (14:50, hora de Uruguay): todo implementado y verificado en local sobre la 0.9.0: Rust 1317, vitest 920, Playwright 105, recorrido 11 de 11, cierre de ventana y medición sobre la app compilada. Cuatro pasadas de seguridad y dos jueces: sin bloqueantes, seguimiento hecho. T12 sigue abierta hasta publicar: los gates `quality`, `conformance` y `memory` se aprueban después de comprobar la release, con la evidencia reunida antes de publicarla.
- 2026-12-23 (15:59, hora de Uruguay): v0.9.0 publicada y comprobada (sumas, firmas, recorrido y medición sobre la portable descargada); CI del PR #50 y de `main` en verde. Gates `quality`, `conformance` y `memory` aprobados; cambio cerrado.

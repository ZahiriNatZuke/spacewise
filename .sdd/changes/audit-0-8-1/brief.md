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

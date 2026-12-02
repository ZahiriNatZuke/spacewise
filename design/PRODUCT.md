# Product

<!-- impeccable:product-schema 1 -->

> Inferido del brief del usuario y del spec SDD (`.sdd/changes/spacewise-mvp/spec.md`); sin entrevista directa (subagente). Supuestos marcados con (supuesto).

## Platform

web

## Stack

Tauri 2 + React + TypeScript, renderizado en WebView2 sobre Windows 11. Sin red en tiempo de ejecución: fuentes y recursos servidos en local.

## Users

Usuarios de Windows 11 con discos que se llenan: desarrolladores (cachés de uv, npm, cargo, node_modules), jugadores (Steam, clips, cachés de shaders) y usuarios técnicos domésticos. Llegan cuando el disco C: está casi lleno o por mantenimiento periódico, con algo de ansiedad: no quieren romper nada.

## Product Purpose

Mostrar con exactitud en qué se usa cada disco (barra por categorías, explorador sunburst/treemap) y liberar espacio de forma segura: recomendaciones ordenadas por espacio recuperable con riesgo, si se regenera y qué se pierde; vista previa exacta antes de limpiar; Papelera por defecto.

## Positioning

Transparencia y seguridad antes que "limpieza mágica": cada byte se explica, cada acción se previsualiza, las zonas protegidas se ven con candado y no ofrecen ninguna acción. Sin telemetría, sin limpieza de registro, sin bundling (frente a CCleaner).

## Operating Context

Escritorio, ventana de app nativa de Windows 11 (barra de título propia, tema claro/oscuro del sistema). Sesiones cortas y esporádicas. Escaneo con progreso y cancelación.

## Capabilities and Constraints

Categorías: Sistema, Aplicaciones, Juegos, Desarrollo, Archivos personales, Temporales y cachés, Nube, Otros, Sistema y no contabilizado, Libre. Riesgo: Seguro / Revisar / (protegido). Borrado definitivo solo con doble confirmación (REQ-050). Idiomas es/en. WCAG 2.2 AA, teclado completo, reducir animaciones.

## Brand Commitments

Nombre: spacewise. Referencia de inspiración (no copia): panel Almacenamiento de macOS. Prohibido: degradados morados o azul-violeta, rejillas de tarjetas con sombra, emojis como iconos, Inter/Roboto/system-ui sin intención, glassmorphism cliché, hero de texto gigante, badges por todas partes, radios enormes, ilustraciones genéricas de IA.

## Evidence on Hand

Sin datos reales todavía: datos de ejemplo sintéticos (C: 465 GB, ~285 GB usados). Investigación en `docs/research/`.

## Product Principles

1. Nada se borra sin vista previa exacta y confirmación.
2. Explicar antes que asustar: lenguaje llano sobre qué se pierde y si se regenera.
3. Lo protegido se ve pero no se toca.
4. Debe sentirse una app nativa de Windows cuidada, no una web.

## Accessibility & Inclusion

WCAG 2.2 AA en claro y oscuro, uso completo con teclado, `prefers-reduced-motion`, sin depender solo del color (patrones/candado/texto).

# Research: In-app help, guided tour and three more languages (0.7.0)

## Current behavior

- Ayuda: `src-tauri/src/shell_open.rs:94-108` abre `docs/guide.{es,en}.md` en GitHub; la usan `AboutScreen.tsx:105`,
  `SummaryScreen.tsx:315,454,521` y `Explorer.tsx:467`. Nada se lee dentro de la app.
- Bienvenida: `src/features/summary/Welcome.tsx`, una pantalla, una sola vez (`welcome_seen`).
- Idiomas: lista en `src/i18n/languages.ts`; catálogos de 1347 líneas; `detectLanguage` solo distingue español.
- Textos del motor por idioma: `src-tauri/src/native_confirm.rs` (`tr`), `crates/cleaner/src/verify/reason.rs` (tabla
  igualada por prueba con los catálogos), `crates/cli/src/notify.rs` y `scheduled.rs`, `src-tauri/src/reports/model.rs`.
- Reglas: 48, con `name/loss/desc/steps` en `_es` y `_en` en `docs/rules/disk-rules-seed.json` (1307 palabras).
- Ventana: `tauri.conf.json` fija 1100x720 y mínimo 960x640. Sin centrar, sin recordar y sin mirar la pantalla. Un portátil
  de 1366x768 al 150 % tiene 911x512 píxeles lógicos: el mínimo no cabe.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `src/i18n`, `scripts/check-i18n-keys.mjs` | Dos catálogos y su paridad | Cinco catálogos, paridad de claves y de `{parámetros}` | `languages.ts`, `index.tsx:203` |
| `docs/guide.*.md` | Guía en GitHub | Fuente única de la ayuda interna, cinco idiomas | `docs/guide.es.md` |
| `src/features/help` (nuevo) | — | Panel, buscador, recorrido | maqueta v07 |
| `crates/cleaner`, `crates/cli`, `src-tauri` | Textos es/en | Cinco idiomas | ver arriba |
| `src-tauri/src/window.rs`, `settings.rs` | Crear la ventana | Ajustar a la pantalla y recordar | `tauri.conf.json:14-26` |

## Existing conventions

- Código en inglés, textos de producto en los catálogos, estilos solo con tokens (`tokens-only.test.ts`), versiones exactas.
- Un catálogo no repite palabras retiradas (`RETIRED` en `check-i18n-keys.mjs`).

## Dependencies and integrations

- driver.js 1.14.0: MIT, sin dependencias, Socket 94 o más en todo; sin `eval`. Publicada el 2026-11-13.

## Risks and unknowns

- Textos más largos en francés e italiano pueden recortarse: se mide con Playwright a 960x640.
- El ajuste de la ventana con varias pantallas reales solo se prueba con funciones puras y en la PC del dueño.

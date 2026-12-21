# Implementation plan: Spacewise 0.7.1: texto de la interfaz sin selección, salvo lo que se copia

## Approach

Una regla global en `global.css` (`body` sin selección y con cursor normal) y una sola marca para
lo copiable: la clase `selectable`, más `code`, `pre`, campos de texto y las clases de error. Las
rutas se marcan con una prop `selectable` de `UntrustedText`, para que cada sitio lo decida a la
vista. Dentro de botones y etiquetas de casillas la selección se anula aunque haya una de esas
marcas. Una prueba de Playwright recorre las pantallas con el mock y falla si cualquier elemento
seleccionable no está en la lista cerrada.

## Ordered tasks

- [x] T1 — Regla global y marcas de lo copiable (REQ-001, REQ-002, REQ-003, REQ-004)
  - Files or modules: src/styles/global.css, src/lib/UntrustedText.tsx, src/features/**/*.tsx, src/features/crash/crash.css
  - Verification: vitest, tsc
  - Depends on: none
- [x] T2 — «Copiar ruta» en el detalle del mapa (REQ-005)
  - Files or modules: src/features/explorer/DetailPanel.tsx, src/i18n/*.json, src/features/explorer/Explorer.test.tsx
  - Verification: vitest, check-i18n-keys
  - Depends on: T1
- [x] T3 — Prueba e2e de selección y cursor (REQ-001, REQ-002, REQ-003, REQ-004)
  - Files or modules: e2e/selection.spec.ts
  - Verification: playwright test e2e/selection.spec.ts
  - Depends on: T1
- [x] T4 — Versión 0.7.1 y CHANGELOG (REQ-006)
  - Files or modules: package.json, src-tauri/tauri.conf.json, Cargo.toml, Cargo.lock, README*.md, CHANGELOG.md, docs/guide.*.md
  - Verification: check:scripts, cargo test
  - Depends on: T1, T2

## Test strategy

- Unit: vitest del botón de copiar con el portapapeles simulado.
- Integration: —
- End-to-end or manual: Playwright con el mock por todas las pantallas; recorrido de la app
  instalada al final.
- Security and secret scanning: personal-security-check antes del commit.

## Migration and compatibility

- Solo CSS y un botón; sin datos ni IPC nuevos.

## Plan review

- [x] Every requirement maps to at least one task and verification step.

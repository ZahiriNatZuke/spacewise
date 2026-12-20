# Implementation plan: Close the findings of the 0.5.3 audit (security, robustness, usability)

## Approach

Tres bloques que no comparten ficheros y pueden avanzar a la vez: motor y seguridad (Rust), CI y documentos, e
interfaz. Lo que ya existe se reutiliza: el juez de permisos de las tareas programadas pasa a un sitio común y lo usan
también el ayudante y la actualización portable; `write_atomic` sirve para los ajustes; `native_confirm` gana un
diálogo. Sin dependencias nuevas: las pruebas de ficheros alterados usan un generador determinista propio. La interfaz
nueva (bienvenida y ayuda) espera a la maqueta aprobada; lo demás no.

## Ordered tasks

- [x] T1 — Juez de permisos común y elevación solo desde carpeta cerrada (REQ-002)
  - Files or modules: módulo nuevo `crates/helper/src/trust.rs` con la lógica pura y un `Probe` (regla: la de las tareas programadas, `exposure_is_closed` más dueño de confianza; `unsafe` se queda en `cleaner::ffi::acl`); `src-tauri/src/scheduled_ipc.rs` pasa a usarlo; `crates/helper/src/launch.rs`; `src-tauri/src/helper_client.rs` (`available` da el motivo); `src-tauri/src/ipc/{scan,elevated}.rs`; `src-tauri/src/portable_update.rs` (`update\` solo se juzga si la carpeta está cerrada); `src/ipc`, `src/features/{summary,cleanup}` y `src/i18n` para explicar por qué no se ofrece
  - Verification: pruebas con un doble del juez (cerrada, abierta, sin ACL, ilegible) y pruebas de la interfaz con el motivo
  - Depends on: none
- [x] T2 — Tres ejecutables en la actualización portable (REQ-003)
  - Files or modules: `src-tauri/src/portable_update.rs`; el protocolo del ayudante (`PROTOCOL`) no se toca
  - Verification: prueba de intercambio de los tres y de vuelta atrás con fallo en cada paso
  - Depends on: T1
- [x] T3 — Confirmación nativa de las limpiezas programadas (REQ-004)
  - Files or modules: `src-tauri/src/native_confirm.rs`, `src-tauri/src/scheduled_ipc.rs` (el diálogo se abre antes de `lock_writes`)
  - Verification: pruebas con el doble del diálogo: crear, cambiar de informe a limpiar, guardar con las mismas reglas, cancelar, modo informe sin diálogo
  - Depends on: T1
- [x] T4 — Marcadores solo por el selector nativo (REQ-005)
  - Files or modules: `src-tauri/src/ipc/{app,commands}.rs`
  - Verification: `cargo test -p spacewise-app the_page_cannot` y `req057`, en verde
  - Depends on: none
- [x] T5 — Guardado durable de ajustes, copia del rechazado y campo de bienvenida vista (REQ-007, REQ-013)
  - Files or modules: `src-tauri/src/settings.rs`, `src-tauri/src/ipc/app.rs`; arranque: sin fichero de ajustes pero con historial o análisis guardados, la bienvenida cuenta como vista
  - Verification: pruebas de formato 6 que abre como vista, de la copia, del temporal y del usuario anterior sin fichero
  - Depends on: T4
- [x] T6 — Disco lleno y unidad que desaparece (REQ-008)
  - Files or modules: función pura que clasifica el código de Windows de un `io::Error` (en `crates/scanner`, reutilizada por `cleaner`), `src-tauri/src/ipc/{error,scan,clean,saved}.rs`, `src/ipc`, `src/features/{scan,cleanup}`, `src/i18n`
  - Verification: pruebas de la clasificación con `io::Error::from_raw_os_error` (112, 39, 21, 15, 55, 1167 y uno ajeno), del código IPC y del mensaje en la interfaz
  - Depends on: none
- [x] T7 — Handles tras analizar y ficheros alterados (REQ-009, REQ-010)
  - Files or modules: `crates/scanner/tests/{handles,mutations}.rs` (binario de prueba propio y una pasada de calentamiento); la cuenta de handles, en un módulo `ffi`
  - Verification: `cargo test -p spacewise-scanner`; `node scripts/check-unsafe.mjs`
  - Depends on: none
- [x] T8 — Firma del actualizador en un job limpio (REQ-001)
  - Files or modules: `.github/workflows/release.yml` (jobs `build` → `sign` → `manifest` → `release`: `sign` solo baja los artefactos y el firmador de `tauri-apps/tauri` fijado por SHA-256; `manifest`, sin clave, arma `latest.json`, `SHA256SUMS` y las notas), `scripts/check-signing-key.mjs` (reglas por job y firmador fijado) y su prueba nueva `scripts/check-signing-key.test.mjs`, `package.json` (`check:scripts`)
  - Verification: en `airlock`, firmar un zip de prueba con el firmador fijado y una clave de prueba y validar que la firma y su comentario son los que acepta `portable_update`; después, la prueba del comprobador
  - Depends on: none
- [x] T9 — Flujo semanal de auditoría y cobertura (REQ-006)
  - Files or modules: `.github/workflows/weekly.yml` (`cargo-llvm-cov` instalado con la acción `taiki-e/install-action` ya fijada; sin umbral; un fallo deja la ejecución en rojo y GitHub avisa al dueño)
  - Verification: `node scripts/check-workflows.mjs`; acciones fijadas por SHA
  - Depends on: none
- [x] T10 — Recorrido sobre la app real en CI (REQ-011)
  - Files or modules: `.github/workflows/journey.yml`, `e2e/installed/`
  - Verification: ejecución del flujo en GitHub; no verificado hasta que el dueño pida el push; si el runner no admite la app, se retira con la evidencia
  - Depends on: T9
- [x] T11 — Tamaño mínimo de ventana (REQ-012)
  - Files or modules: `src-tauri/tauri.conf.json`, `e2e/layout.spec.ts`
  - Verification: `pnpm playwright test e2e/layout.spec.ts`, 3 de 3 en verde a 960x640, 1000x700 y 1280x800
  - Depends on: none
- [x] T12 — Plurales y lista de idiomas (REQ-016)
  - Files or modules: `src/i18n/{index.tsx,format.ts,es.json,en.json}`, `scripts/check-i18n-keys.mjs`, usos en `src/features`
  - Verification: pruebas de `translate` con 0, 1 y 2 en los dos idiomas
  - Depends on: none
- [x] T13 — Textos sin jerga y aviso informativo (REQ-015)
  - Files or modules: `src/i18n/{es,en}.json`, `src/features/{cleanup,duplicates}`
  - Verification: pruebas de las pantallas; capturas
  - Depends on: T12
- [x] T14 — Maquetas de bienvenida y ayuda (REQ-013, REQ-014)
  - Files or modules: `design/mockups/v06/`
  - Verification: aprobación del dueño, recogida en `design/APPROVED`
  - Depends on: none
- [x] T15 — Bienvenida y ayuda en la app (REQ-013, REQ-014)
  - Files or modules: `src/features/welcome/`, `src/app`, `src/features/summary`, `src-tauri/src/ipc/app.rs` (enlace a la guía), `src/i18n`
  - Verification: pruebas de componentes, axe y recorrido en `e2e/`
  - Depends on: T5, T12, T13, T14 (con `design/APPROVED` al día)
- [x] T16 — Documentos y capturas al día (REQ-017)
  - Files or modules: `SECURITY*.md`, `docs/security/threat-model*.md` (incluido que una carpeta que el propio usuario puede escribir se acepta), `docs/guide.*`, `docs/privacy*`, `docs/*.png`, `CHANGELOG.md`
  - Verification: revisión; `node scripts/check-personal-paths.mjs`
  - Depends on: T1, T15
- [x] T17 — Cerrar los cambios SDD viejos (REQ-018)
  - Files or modules: `.sdd/changes/spacewise-0-4`, `.sdd/changes/spacewise-0.3`; solo con la CLI de `personal-harness` y con evidencia real de cada gate; lo que no tenga evidencia se le cuenta al dueño
  - Verification: `personal-harness sdd check`
  - Depends on: none

## Test strategy

- Unit: cada tarea de Rust añade pruebas junto al módulo, con dobles de `Probe`, del diálogo y del sistema de ficheros; las de interfaz, con Vitest.
- Integration: `crates/scanner/tests`, `cargo test --workspace`, contrato mock/real de `src/ipc`.
- End-to-end or manual: Playwright (maquetación a 960x640, bienvenida, axe); al final, recorrido por CDP sobre la app compilada en un escritorio oculto.
- Security and secret scanning: `check-signing-key`, `check-workflows`, `check-personal-paths`, `cargo deny`, revisión de seguridad del diff al cerrar.

## Migration and compatibility

- Formato de ajustes 6 → 7 (campo de bienvenida vista). Un fichero 6 abre con el campo en «vista». Una app 0.5.x que encuentre un 7 lo trata como de solo lectura, como ya hace con cualquier formato más nuevo.
- `release.yml` cambia la forma de firmar, no lo que se publica: mismos ficheros, mismas firmas, mismo `latest.json`.
- La portable en un volumen sin ACL pierde lo que pide administrador; lo demás sigue igual.

## Plan review

- [x] Every requirement maps to at least one task and verification step.
- [x] Risky or destructive operations have safeguards and rollback.
- [x] Dependencies and configuration changes are explicit.
- [x] The plan does not include unrelated work.

Revisión adversarial independiente del 2026-12-19: 2 bloqueantes, 10 importantes y 5 menores, todos recogidos arriba:
`update\` solo se juzga con la carpeta cerrada; job `manifest` entre la firma y la publicación y prueba del firmador en
`airlock`; el protocolo del ayudante no cambia; el juez vive en `crates/helper`; la confirmación va en todo guardado en
modo limpiar y antes del bloqueo de escritura; la bienvenida no le sale a quien ya tiene datos; los fallos de disco se
clasifican por código en una función pura; REQ-011 tiene salida definida; la cobertura usa `cargo-llvm-cov` sin umbral.
T4 y T11 se implementaron antes de este gate (desliz de orden, anotado en el registro del brief) y quedan como hechas.

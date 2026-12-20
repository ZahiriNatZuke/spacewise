# Research: Close the findings of the 0.5.3 audit (security, robustness, usability)

## Current behavior

Base: revisión de la 0.5.3 del 2026-12-19 (seguridad, robustez y rendimiento, interfaz). Los puntos de más peso se
comprobaron en el código ese mismo día. Lo observado, por pieza:

- **Publicación.** `release.yml` tiene dos jobs: `build` (clona, instala, compila, empaqueta y firma con la clave del
  actualizador) y `release` (publica). La clave está en el `env` de un solo paso (`release.yml:106-123`), pero ese paso
  ejecuta `pnpm tauri signer sign` desde `node_modules`, en el runner donde antes corrieron `build.rs`, vite y sus
  plugins. `scripts/check-signing-key.mjs` solo mira el texto de cada paso, no que el job esté limpio.
- **Ayudante elevado.** `crates/helper/src/launch.rs:38-43` toma `spacewise-helper.exe` de la carpeta del `.exe` y
  `:64-75` lo lanza con `runas` sin mirar permisos. `SystemElevation::available` (`src-tauri/src/helper_client.rs:86`) solo
  comprueba que el fichero exista. Las tareas programadas sí juzgan carpeta y CLI: `closed_to_others` y
  `exposure_is_closed` (`src-tauri/src/scheduled_ipc.rs:253-320`, sobre `spacewise_cleaner::ffi::acl::exposure`).
- **Actualización portable.** `EXECUTABLES` (`src-tauri/src/portable_update.rs:22`) lista dos ejecutables; el zip trae
  tres (`scripts/release/package-portable.ps1:26`). `apply_staged` y `swap` (`:245-300`) recorren esa lista.
- **Limpiezas programadas.** `create_scheduled_impl` y `update_scheduled` (`src-tauri/src/scheduled_ipc.rs:705`, `:874`)
  no pasan por `native_confirm`. El borrado definitivo y las acciones elevadas sí (`ipc/clean.rs:925`,
  `ipc/elevated.rs:136`).
- **Marcadores.** `set_settings_notify` (`src-tauri/src/ipc/app.rs:90-104`) acepta `markers` con valores de hasta 1024
  caracteres desde la WebView. `pick_marker_folder` (`ipc/app.rs:174`) es la vía con selector nativo. El frontend no
  manda marcadores por `set_settings` (`grep markers src/features/settings`: sin resultados fuera de pruebas).
- **Ajustes.** `save` (`src-tauri/src/settings.rs:344-350`) escribe con `fs::write` y `rename`, sin `sync_all`.
  `write_atomic` (`crates/cleaner/src/scheduled_store.rs:356`) sí sincroniza. Un fichero dañado da los valores por
  defecto con el motivo (`settings.rs:248-255`) y se pierde al siguiente guardado: no queda copia.
- **Ventana.** `tauri.conf.json:17-19` da 1100x720 y nada fija un mínimo (`src-tauri/src/window.rs:78`). Las pruebas de
  maquetación llegan a 1000x700 (`e2e/layout.spec.ts:30`).
- **Primer uso y ayuda.** No hay pantalla de bienvenida en `src/features`. Ningún enlace a la guía dentro de la app.
  «Acerca de» abre dos formularios de GitHub (`src/features/about/AboutScreen.tsx:101-116`).
- **Textos.** `translate` (`src/i18n/index.tsx:36`) solo sustituye `{nombre}`; los plurales son claves sueltas
  (`cleanup.chosenOne`/`chosenMany`) y hay claves sin singular (`cleanup.folders`: «{count} carpetas»). Idiomas fijos a
  `es`/`en` (`src/i18n/format.ts:3`).
- **Pruebas.** Playwright corre contra `src/ipc/mock.ts`; el recorrido sobre la app instalada (`e2e/installed/*.mjs`) es
  manual. Sin pruebas de disco lleno, de unidad que desaparece ni de handles tras escanear. `ci.yml` no tiene `schedule`.
- **Documentos.** `SECURITY.md:41` dice que aún no hay versiones publicadas. `spacewise-0-4` sigue en `implementing`.

Nota: lo anterior describe la 0.5.3 (`main` en `92f583d`). En la rama, `set_settings` desde la ventana y el tamaño
mínimo ya están cambiados (T4 y T11).

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `.github/workflows/release.yml`, `scripts/check-signing-key.mjs` | Compilar, firmar y publicar | Job de firma aparte y comprobación más estricta | `release.yml:74-123` |
| `crates/helper/src/launch.rs`, `src-tauri/src/helper_client.rs`, `src-tauri/src/ipc/{elevated,scan}.rs` | Lanzar el ayudante con UAC | Juez de permisos antes de ofrecer la elevación, y su motivo en la UI | `launch.rs:38-75` |
| `src-tauri/src/portable_update.rs` | Preparar y aplicar la actualización portable | Tres ejecutables | `portable_update.rs:22` |
| `src-tauri/src/scheduled_ipc.rs`, `src-tauri/src/native_confirm.rs` | Crear y cambiar tareas | Diálogo nativo en modo limpiar | `scheduled_ipc.rs:705` |
| `src-tauri/src/ipc/app.rs` | Guardar ajustes | Los marcadores no entran por `set_settings` | `ipc/app.rs:95-104` |
| `src-tauri/src/settings.rs` | Leer y guardar ajustes | Escritura sincronizada, copia del dañado, campo de bienvenida vista (formato 7) | `settings.rs:344-350` |
| `src-tauri/src/window.rs`, `tauri.conf.json` | Ventana | Tamaño mínimo | `window.rs:78` |
| `src/features/*`, `src/app`, `src/i18n` | Interfaz y textos | Bienvenida, ayuda, textos, plurales | ver arriba |
| `crates/scanner`, `crates/cleaner`, `src-tauri/src/ipc/scan.rs` | Escaneo y limpieza | Errores específicos (disco lleno, unidad ausente) y pruebas | sin manejo específico |
| `.github/workflows/ci.yml` y uno nuevo | CI | Auditoría semanal; recorrido sobre la app real | `ci.yml:3-6` |
| `SECURITY*.md`, `docs/security/threat-model*.md`, `README*`, `docs/guide.*` | Documentos | Puesta al día | `SECURITY.md:41` |

## Existing conventions

- Código y mensajes del programa en inglés; textos de la UI en `src/i18n/{es,en}.json` con paridad comprobada por
  `scripts/check-i18n-keys.mjs`. Colores solo por tokens (`src/styles/tokens-only.test.ts`), sin columnas automáticas.
- Clippy sin `unwrap` ni `expect`; `unsafe` solo en módulos `ffi`. Versiones exactas.
- Lo destructivo o persistente se confirma con `native_confirm` (TaskDialog), que el JS no puede pulsar.
- La UI no se implementa sin maqueta aprobada por el dueño (`design/mockups/vNN/`, `design/APPROVED`).
- Pruebas de la app real por CDP en un escritorio oculto (`e2e/installed/launch-hidden.ps1`).
- Commit y push solo cuando el dueño lo pide.

## Dependencies and integrations

- Sin dependencias nuevas de Cargo ni de npm. La firma en un job limpio necesita un firmador que no venga de
  `node_modules`: el binario oficial de `tauri-cli` publicado en las releases de `tauri-apps/tauri`, fijado por SHA-256.
- Ajustes de GitHub fuera del código (los decide el dueño): alertas de Dependabot y un *environment* con aprobación.
- El formato de ajustes pasa de 6 a 7 (campo nuevo); el CLI comparte ese fichero.

## Risks and unknowns

- **Sin confirmar:** que la release de `tauri-cli` de la versión fijada traiga un binario suelto para Windows o Linux
  cuyo `signer sign` dé la misma firma y el mismo comentario que hoy (`portable_update.rs:92-117` exige que el comentario
  firmado nombre el zip y la versión). Se valida antes de tocar `release.yml`; si no sirve, el plan B es firmar con
  `minisign` fijado por hash.
- **Sin confirmar:** que el recorrido sobre la app real pueda correr en un runner de GitHub (escritorio oculto, WebView2).
- **Hecho:** el juez de permisos deja sin elevación a la portable en FAT32/exFAT, que no tiene ACL. La app sigue
  arrancando desde cualquier carpeta (decisión del 2026-12-03); solo deja de ofrecer lo que pide administrador.
- **Hecho:** la firma Authenticode de producción no entra: depende de un certificado que hoy no existe.

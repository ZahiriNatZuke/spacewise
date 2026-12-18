# Verification: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Environment

- Revision: rama `feat/spacewise-0-5`, sobre `12a6c80`.
- Relevant runtime and tool versions: Windows 11 compilación 26200, Rust y Node fijados por el proyecto, pnpm 11.17.0,
  Tauri 2.13.0, Playwright con el simulador de la app y la app real en un escritorio oculto (`e2e/installed`).

## Evidence

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | `cargo test -p spacewise-cleaner` (`tests/child_env.rs`) y orden real de NuGet con el entorno de la app | pass | Las carpetas de programas llegan solo a `dotnet`; la orden vacía sus cachés |
| REQ-002 | `src/features/summary/summary.test.tsx`, `crates/scanner/tests/persist.rs` | pass | La oferta desaparece tras analizar como administrador y vuelve con un análisis normal, también guardado |
| REQ-003 | `e2e/buttons.spec.ts` en todas las pantallas | pass | Texto centrado dentro del margen pedido |
| REQ-004 | `src/app/navigation.test.tsx`, `src/app/expert-shell.test.tsx` | pass | «Duplicados» antes de «Historial», sin marca amarilla |
| REQ-005 | `src/features/duplicates/DuplicatesScreen.test.tsx` | pass | Grupos cerrados con nombre, copias y espacio |
| REQ-006 | `src/features/cleanup/cleanup-flow.test.tsx`, `e2e/a11y.spec.ts` (cabecera fija) | pass | Lo esencial queda arriba al desplazar la lista |
| REQ-007 | Pruebas de `src/components` | pass | La barra amarilla nunca se repite; quieta con «reducir animaciones» |
| REQ-008 | `src/features/history`; capturas en claro y oscuro; paletas con el validador de color | pass | Verde liberado, azul Papelera, escala redonda, etiqueta con signo |
| REQ-009 | `src/lib/accent.test.ts`; acento real leído en la app | pass | Todo acento se ajusta a 4,5:1; la app real leyó el de Windows |
| REQ-010 | `src/features/about`; app real | pass | Versión, código, desarrollador y licencia |
| REQ-011 | `src-tauri/src/shell_open.rs`; app real: una dirección como identificador | pass | Rechazada; las direcciones las compone Rust |
| REQ-012 | `src-tauri/src/reports/model.rs`, `ipc/tests/reports.rs`; informe real | pass | Solo los diez campos del contrato, sin rutas |
| REQ-013 | `src/features/crash`, `ipc/tests/reports.rs`; aviso en la app real | pass | Enseña el texto exacto, también si el motor falla con la app viva; «No enviar nunca» borra lo pendiente y no vuelve al guardar otro ajuste |
| REQ-014 | `pnpm test:reports` (81); servicio desplegado: 404, 405, 413, 415 y 400 en vivo | pass | El envío completo hasta GitHub espera al token del dueño (ver abajo) |
| REQ-015 | `src-tauri/src/settings.rs`, `ipc/tests/reports.rs` | pass | Formato 6; el CLI lo lee |
| REQ-016 | Lectura cruzada de privacidad, guía, README y modelo de amenazas con el código | pass | Dos conexiones declaradas, campos y destino de los informes, F10 en el modelo |
| REQ-017 | `appearance.rs`; app real con los atributos de la ventana leídos a Windows | pass | Acrílico activo (`backdrop=3`) y siempre oscuro (`dark=1`); contenido opaco |
| REQ-018 | Batería e2e, accesibilidad y capturas revisadas en claro y oscuro | pass | Marco verde, bloques redondeados, transiciones breves |

## Commands

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| build | `cargo build` dentro de `tauri build --debug --no-bundle` y `vite build` | pass | App arrancada en el escritorio oculto |
| package | `pnpm tauri build --debug --no-bundle`; los paquetes los hace y firma `release.yml` | pass | `Spacewise.exe` portable probado |
| test | `cargo test --workspace`, `vitest run`, `test:reports` | pass | 1.147 + 771 + 81 |
| e2e | `playwright test --workers=3` | pass | 38 de 38 |
| lint | `cargo clippy --workspace --all-targets -- -D warnings`, `eslint . --max-warnings 0` | pass | Sin avisos |
| format | `cargo fmt --all -- --check`, `prettier --check .` | pass | Sin diferencias |
| typecheck | `tsc -b --noEmit` | pass | Sin errores |
| supply-chain | Versiones exactas, claves de idioma, rutas personales, `cargo deny check` | pass | `reqwest` ya estaba en el lock: no entra ningún paquete nuevo |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes.
- [x] No unrelated changes are present.

## Deviations and residual risk

- El envío real de un informe hasta GitHub no se ha probado: falta guardar el token en el servicio. Sin él el servicio
  responde 503, la app reintenta una vez en el siguiente arranque y no molesta a la persona.
- El material de la ventana se comprobó leyendo a Windows sus atributos; en el escritorio oculto no se ve pintado.
- Una prueba de tareas programadas (`a_clean_task_stores_the_approved_preview…`) falló una vez durante el desarrollo, con
  otra compilación a la vez. No volvió a fallar en la batería completa ni en seis pasadas con cuatro hilos.
- Un fallo al proteger la carga de bibliotecas, antes de conocer la carpeta de datos, no deja informe: solo el mensaje.
- Cualquiera que conozca la dirección del servicio puede gastar el cupo del día (riesgo aceptado en el modelo de amenazas).

## Published release

- `v0.5.0` sobre `34806f7`, con la CI del PR #25 y la de `main` en verde. Primer intento del PR en rojo por una prueba de
  tamaños que leía antes de que Windows escribiera los datos; corregida con `sync_all`.
- Descarga anónima: sumas de los seis ficheros, firmas del instalador y del portable (y rechazo de un byte cambiado), y
  `latest.json` en 0.5.0 con la firma del instalador.
- El portable publicado arranca en el escritorio oculto y pasa `e2e/installed/v05.mjs`. Sin rutas de perfil en los `.exe`.

## Real delivery (REQ-014)

- El servicio tiene su secreto `GITHUB_TOKEN`. Dos informes iguales por HTTP: un solo asunto (#26) con dos apariciones.
- El portable publicado, con un informe de prueba en su carpeta, lo enseñó, lo envió con «Solo esta vez» y lo borró: el mismo
  asunto pasó a tres. Está cerrado como prueba.
- El informe se dejó en la carpeta a mano; no se provocó un fallo del motor en la versión publicada.

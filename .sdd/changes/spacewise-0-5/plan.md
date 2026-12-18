# Implementation plan: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Approach

Primero los fallos, sin esperar a las maquetas. Después, con las maquetas aprobadas, la interfaz. El informe de error va en dos
mitades con un contrato fijo: la app crea, enseña y envía; el servicio valida y habla con GitHub. El servicio no usa paquetes
externos. Sin él publicado, la app guarda el informe y no falla.

## Ordered tasks

- [x] T1 — Carpetas de programas para `dotnet` (REQ-001)
  - Files or modules: `crates/cleaner/src/{child_env,ffi/known_folder}.rs`
  - Verification: `cargo test -p spacewise-cleaner --test child_env`, con `dotnet` real
  - Depends on: none
- [x] T2 — Saber si un análisis fue elevado, también guardado (REQ-002)
  - Files or modules: `crates/scanner/src/persist.rs`, `src-tauri/src/ipc/{scan,saved,read}.rs`, `src/ipc`, `src/app/state.tsx`, `src/features/summary`
  - Diseño: va en el byte reservado de la cabecera, que hoy se escribe a 0 y se ignora: el fichero abre en las dos versiones. Un guardado antiguo con posición del diario fue elevado; sin ella, normal
  - Verification: casos normal, elevado, elevado que cae a normal y guardado antiguo con y sin diario
  - Depends on: none
- [x] T3 — Centrado del texto de todos los botones (REQ-003)
  - Files or modules: `src/styles/{global,tokens}.css`, `src/components/segmented.css`, `e2e/buttons.spec.ts`
  - Verification: tinta medida a tres escalas. T5 a T10 añaden su pantalla a la prueba y T13 la repite entera
  - Depends on: none
- [x] T4 — Maquetas de Duplicados, Historial, limpieza, acento, Acerca de e informe (REQ-004, REQ-005, REQ-006, REQ-008, REQ-009, REQ-010, REQ-013)
  - Files or modules: `design/mockups/v05/`
  - Verification: visto bueno del dueño
  - Depends on: none
- [x] T5 — Barra lateral y Duplicados (REQ-004, REQ-005)
  - Files or modules: `src/app/Shell.tsx`, `src/features/duplicates`
  - Verification: pruebas de navegación, selección y búsqueda en marcha
  - Depends on: T4
- [x] T6 — Limpieza en curso, barra de progreso y animación de carga (REQ-006, REQ-007)
  - Files or modules: `src/features/cleanup`, `src/components`
  - Verification: pruebas de componentes y recorrido
  - Depends on: T4
- [x] T7 — Historial (REQ-008)
  - Files or modules: `src/features/history`
  - Verification: pruebas de signo y color
  - Depends on: T4
- [x] T8 — Ajustes en formato 6 y acento (REQ-009, REQ-015)
  - Files or modules: `src-tauri/src/settings.rs`, comando que lee el color de Windows, `src/lib`, `src/features/settings`
  - Verification: migración del formato 5, la CLI lee un fichero 6, contraste con colores extremos y sin color legible queda el de Spacewise
  - Depends on: T4
- [x] T9 — Acerca de y formularios de GitHub (REQ-010, REQ-011)
  - Files or modules: `src/features/settings`, `src-tauri/src/shell_open.rs`, `.github/ISSUE_TEMPLATE/`
  - Verification: lista cerrada de direcciones
  - Depends on: T4
- [x] T10 — Informe de error en la app (REQ-012, REQ-013)
  - Files or modules: `src-tauri/src/crash.rs`, `src-tauri/src/main.rs`, `src-tauri/src/ipc/app.rs`, `src/features/report`
  - Diseño: el aviso de pánico solo escribe un fichero, sin candados, red ni ajustes. `fail_to_start` llama al mismo generador. Comando propio que cambia solo el permiso
  - Verification: nombre suelto, ruta con espacios, UNC, `\\\\?\\` y `expect` con un nombre dentro; lugar en una dependencia; pánico con el candado de ajustes tomado; ajustes rechazados y de solo lectura; cero conexiones con «nunca»; borrado de datos con un envío en curso
  - Depends on: T8, T11
- [x] T11 — Contrato y servicio de informes (REQ-014)
  - Files or modules: `services/reports/` (primero `contract.json`, con ejemplos válidos e inválidos que leen las pruebas de Rust y las del servicio), `package.json`, `.sdd/project.json`, `.github/workflows/ci.yml`
  - Diseño: la firma de agrupación se calcula en el servicio y se reserva en el Durable Object antes de llamar a GitHub. Límite por origen con el limitador de Cloudflare, que no guarda la dirección
  - Verification: `node --test` con GitHub simulado: concurrencia, respuesta perdida, cupo agotado, interruptor
  - Depends on: none
- [x] T12 — Documentación, textos y modelo de amenazas (REQ-016)
  - Files or modules: `README*`, `SECURITY*`, `docs/`, `src/i18n/{es,en}.json`, `CHANGELOG.md`
  - Verification: revisión; flujo app, servicio y GitHub en los dos idiomas
  - Depends on: T9, T10, T11
- [ ] T14 — Publicar el servicio: token como secreto, dirección que compila la app y envío real (REQ-014)
  - Files or modules: cuenta de Cloudflare, `services/reports/README.md`
  - Verification: un issue creado, repetido y cerrado de extremo a extremo
  - Depends on: T11
- [x] T15 — Material de la ventana (REQ-017)
  - Files or modules: `src-tauri/src/{window,glass,settings}.rs`, `src/app`, `src/styles`, `src/features/settings`
  - Diseño: ventana siempre transparente con fondo opaco en CSS salvo con material. `set_effects` nunca da error: se comprueba antes la compilación y el registro. Comando propio y estrecho, sin permisos de ventana para la página. Se pone antes de enseñar la ventana
  - Verification: casos de compilación, transparencia apagada y contraste alto; capturas de la ventana real
  - Depends on: T8
- [x] T16 — Renovación visual (REQ-018)
  - Files or modules: `src/styles`, todas las pantallas de `src/features`
  - Verification: capturas en claro y oscuro a 1000, 1280 y 1920 px; recorrido y accesibilidad
  - Depends on: T5, T6
- [ ] T13 — Revisión, recorrido en la app instalada y publicación (REQ-001, REQ-014)
  - Files or modules: `verification.md`, `review.md`
  - Verification: comandos de `.sdd/project.json`, CI y comprobación de lo publicado
  - Depends on: T1, T2, T3, T5, T6, T7, T8, T9, T10, T11, T12, T14, T15, T16

## Test strategy

- Unit: Rust, vitest y pruebas del servicio con `node --test`.
- Integration: contrato del informe compartido entre la app y el servicio.
- End-to-end or manual: Playwright y app instalada en escritorio oculto.
- Security and secret scanning: revisión del informe, del servicio y del envío; comprobación de secretos antes de cada commit.

## Migration and compatibility

- Ajustes 5 a 6: los campos que faltan toman su valor por defecto. Una 0.4.2 abre el formato 6 en solo lectura y con los valores por defecto mientras tanto: se dice en las notas.
- Un análisis guardado antiguo se trata como elevado solo si guarda la posición del diario.

## Rollback

- Servicio: variable `ENABLED` en «false», que responde 410; versión anterior desde Cloudflare; el token se revoca en GitHub.
- Token caducado: los informes se guardan en el servicio y se crean los issues al renovarlo. La fecha se anota en su README.
- App: una 0.5.1 por el actualizador. Con el servicio apagado, la app borra el informe y sigue.

## Plan review

- [x] Every requirement maps to at least one task and verification step.
- [x] Risky or destructive operations have safeguards and rollback.
- [x] Dependencies and configuration changes are explicit.
- [x] The plan does not include unrelated work.

Revisión adversarial del 2026-12-18: 1 hallazgo que bloqueaba (mensaje libre en un issue público), 8 importantes y 2 menores,
todos incorporados arriba.

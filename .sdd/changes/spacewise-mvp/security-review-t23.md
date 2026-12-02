# Checkpoint de seguridad T23 (2026-12-02)

Dos revisores `personal-security-reviewer` (Opus `medium`), solo lectura: parte A (IPC, capabilities, CSP, ajustes,
instancia única, DLL, updater) y parte B (tareas programadas).

## Parte B — tareas programadas

Veredicto: **dos bloqueantes (B1, B2)**.

| # | Gravedad | Dónde | Qué falla | REQ | Vuelve a | Estado |
|---|---|---|---|---|---|---|
| B1 | Bloqueante | `crates/scheduler/src/definition.rs:155`, `xml.rs:186`; `crates/cli/src/main.rs:30-52`, `clean.rs:20-22` | La tarea lanza `spacewise-cli.exe --task <id>`, pero el CLI solo acepta `--task` dentro de `clean`: cada ejecución programada muere con error de uso, sin resultado ni aviso. Ningún test pasa `def.arguments` por el `Cli` de clap. | REQ-067, REQ-069 | T22 | cerrado (`066d5d9`) |
| B2 | Bloqueante | `src-tauri/src/scheduled_ipc.rs:206-210`, `state.rs:103`, `main.rs:84-87` | `installed_cli()` acepta la carpeta del `.exe` en marcha: una copia portable o copiada reescribe todas las tareas para que apunten a ella (contra `spec.md:444-445` y REQ-079); con la carpeta escribible por otro usuario, ejecución de código ajeno con la cuenta de la víctima. | REQ-070, REQ-079 | T22 (T42) | cerrado (`066d5d9`) |
| B3 | Media (falta confirmar en Windows) | `crates/scheduler/src/ffi/com.rs:111-122`, `xml.rs:141-205`, `real.rs:83-109` | `\Spacewise\` es común al equipo: se usa sin mirar dueño ni DACL; `list`, `correct_cli_paths` y `remove_all` tocan tareas de otros usuarios y `parse` ignora `<UserId>`. | REQ-067, REQ-070, REQ-072 | T22 | cerrado (`066d5d9`) |
| B4 | Baja | `crates/scheduler/src/scheduler.rs:58`, `real.rs:103-107` | `correct_cli_paths` y `remove_all` se cortan en el primer error. | REQ-070, REQ-072 | T22 | cerrado (`066d5d9`) |
| B5 | Baja | `src-tauri/src/scheduled_ipc.rs:424-448` | La corrección de arranque no toma `WRITE_LOCK`: puede revertir una edición concurrente del horario. | REQ-070, REQ-071 | T22 | cerrado (`066d5d9`) |
| B6 | Baja | `crates/scheduler/src/scheduler.rs:57-58`, `xml.rs:191-204` | La corrección conserva campos cambiados de la tarea y `parse` admite más de un `<Exec>`. | REQ-067 | T22 | cerrado (`066d5d9`) |

Correcto: cuenta y privilegios (`InteractiveToken` + `LeastPrivilege`), escapado e ids, la UI no manda rutas, COM y
`unsafe`, sin `unwrap`, rollback de `tasks.json`, id en el CLI.

Para el modelo de amenazas: amenaza nueva de carpeta `\Spacewise\` común (F6); F6-5 con `InstallLocation` de `HKCU`
y nunca `current_exe`; F3-6 sin borrar tareas ajenas ni cortarse por un error; verificar la acción registrada con el
lector de argumentos real del CLI y dejar rastro de un fallo antes de `run_task`.

## Parte A — IPC, ajustes y updater

Veredicto: **sin bloqueantes de seguridad**; A1 deja el updater sin funcionar y reabre T24.

| # | Gravedad | Dónde | Qué falla | REQ | Vuelve a | Estado |
|---|---|---|---|---|---|---|
| A1 | Importante (falla cerrado) | `src-tauri/src/updater_ipc.rs:161, 198` | Funciones síncronas con `#[tauri::command(async)]` llaman a `async_runtime::block_on` dentro de tokio: panic «Cannot start a runtime from within a runtime» en cada llamada; los tests usan `Fake`. | REQ-046, REQ-052, REQ-061 | T24 | cerrado (`2d9a836`) |
| A2 | Importante | `src-tauri/src/ipc/app.rs:86-100` | `delete_local_data` no mira `is_busy` ni toma el mutex de limpieza: borra `operations\`, aprobaciones y `scheduled\` a mitad de una limpieza. | REQ-034, REQ-049, REQ-078 | T21 | cerrado (`2d9a836`) |
| A3 | Menor | `src-tauri/src/updater.rs:64-97`, `updater_ipc.rs:170-176` | Las redirecciones de la descarga no se filtran por dominio; la integridad la da minisign. | REQ-048, REQ-058 | T24 | aceptado: se corrige el plan y el modelo de amenazas |
| A4 | Menor | `src-tauri/src/ffi/dialogs.rs:103-113, 204` | Diálogos nativos sin ventana dueña: pueden quedar detrás y no son modales. | REQ-050, REQ-076 | T20 | cerrado (`2d9a836`) |
| A5 | Menor (doc) | `src-tauri/src/ipc/guard.rs:4-5` | El comentario dice `panic = "abort"`; el perfil tiene `unwind`, del que depende REQ-061. | REQ-061 | T20 | cerrado (`2d9a836`) |

Correcto: ningún comando recibe rutas, URLs ni flags; errores cerrados; ajustes con `deny_unknown_fields` y límites;
capabilities mínimas sin permisos de plugin; CSP estricta; navegación cerrada; updater con endpoint fijo, sin downgrade,
interruptor y portable respetados; diálogos con «Cancelar» por defecto; instancia única; DLL. Pendiente de otras
tareas: `/DEPENDENTLOADFLAG` y `/DELAYLOAD` (T35), DLL y DACL en portable (T42). No revisado: `logging.rs`,
`platform.rs`, `state.rs`, `scan.rs`, `cleanup.rs`, `webview2.rs`, `app.manifest`.

Para el modelo de amenazas: redirecciones sin filtrar (la garantía es la firma); `delete_local_data` sin diálogo
nativo (riesgo residual, serializado con el mutex); notas de versión como texto no confiable en T28; no usar
`block_on` en comandos `async`; la protección de panics depende de `panic = "unwind"`; flags de enlazado pendientes de T35.
### Cierre de la parte A (`2d9a836`)

- A1: comandos `async fn`, `UpdateBackend` async, diálogo en `spawn_blocking`, `fenced()` convierte un panic de la
  tarea en `Internal`; test con `PluginBackend` real dentro de tokio (endpoint local que se rechaza) y test que prohíbe
  `block_on(` en producción.
- A2: `Busy` con análisis o limpieza en curso; borrado dentro de `with_mutex`. `scheduled\` se sigue borrando: el spec
  no pide conservarlo, y una tarea sin definición termina `Invalid` sin tocar nada.
- A4: `owner_window()` busca la ventana visible sin dueño del proceso (sin tocar `state.rs`/`main.rs`).
- A5: comentario corregido y test que exige `panic = "unwind"` en `[profile.release]`.
### Cierre de la parte B (`066d5d9`)

- B1: acción `clean --task <id>` (`task_arguments`), probada con el `Cli` real de clap; un error de uso con un id válido
  deja un resultado `Invalid`.
- B2: `installed_cli_with(&dyn InstallProbe)`: `HKCU\...\Uninstall\Spacewise\InstallLocation` (sin comillas ni barra
  final) y la carpeta del `.exe`, normalizadas por handle; si no coinciden, `None` y `UnsupportedInPortable`.
- B3: tareas en `\Spacewise\<SID>\` con `D:P(A;OICI;FA;;;<SID>)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)`; dueño comprobado al
  reutilizarla (`UntrustedFolder`); `parse` rechaza `<UserId>` ajeno y más de un `<Principal>`.
- B4: `PathCorrection.failed` y `RemoveReport { deleted, failed, warnings }`; `tasks remove-all` sale con 1 si algo falla.
- B5: `correct_at_startup` toma `lock_writes()`.
- B6: la corrección rehace la tarea con `TaskDefinition::new`; `parse` rechaza más de un `<Exec>` y otras acciones.
- Spec actualizado (REQ-067, REQ-070, REQ-072).

Pendiente para otras tareas:
- T35: el desinstalador ejecuta `tasks remove-all` como el propio usuario y trata el código 1 como aviso; confirmar con
  una instalación real el nombre de la clave `...\Uninstall\Spacewise` y las comillas de `InstallLocation`.
- T42: el CLI rechaza `tasks` y `clean --task` en la portable; `installed_cli_with` puede pasar a un crate compartido.
- T39 (manual): con dos cuentas estándar, que la segunda pueda crear su subcarpeta dentro de un `\Spacewise\` creado
  por la primera, y que no pueda tocar la de la otra.
## Ronda 2 (confirmación, 2026-12-02)

A1, A2, A4, A5 y B1-B6 confirmados cerrados (A3 aceptado). **Ningún bloqueante abierto: T23 pasa.** B3 queda
pendiente de la prueba manual con dos cuentas (T39): herencia `OICI` en las tareas y `<UserId>` guardado como SID.

| # | Gravedad | Dónde | Qué falla | REQ | Vuelve a | Estado |
|---|---|---|---|---|---|---|
| C1 | Media (depende del instalador) | `src-tauri/src/scheduled_ipc.rs:287-298` | `installed_cli_with` no comprueba que la carpeta de instalación y `spacewise-cli.exe` estén cerrados a escritura para otros usuarios (instalación en `D:\Apps\...` hereda «Usuarios autentificados: Modificar»). | REQ-059, REQ-070 | T22, T35 | cerrado |
| C2 | Baja | `src-tauri/src/scheduled_ipc.rs:296` | La acción se forma con `InstallLocation` crudo, no con la ruta final comprobada. | REQ-070 | T22 | cerrado |
| C3 | Baja | `src-tauri/src/ipc/app.rs:87-95` | `hub.is_running()` se mira antes de tomar el mutex. | REQ-049 | T21 | cerrado |

C1-C3 cerrados: `exposure()` en `cleaner/src/ffi/acl.rs` (dueño de confianza y ninguna ACE de escritura para otro SID en la carpeta y el CLI), ruta final sin `\\?\` en la acción, y `ScanHub::while_idle` impide empezar un análisis durante el borrado. 127 tests de la app en verde.

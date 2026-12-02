# Checkpoint de seguridad T19 — ronda 1 (2026-12-02)

Revisor: `personal-security-reviewer` (Opus `medium`), solo lectura, sin Bash ni `local_*`.

## Veredicto

Ronda 1: un bloqueante (H1). Tras las rondas 2 y 3: **ningún bloqueante abierto; T19 pasa** (2026-12-02).

## Hallazgos

| # | Gravedad | Dónde | Qué falla | REQ | Vuelve a | Estado |
|---|---|---|---|---|---|---|
| H1 | Bloqueante | `crates/rules/src/candidates.rs:175-176`, `crates/rules/src/protected.rs:437-441`, `crates/cleaner/src/walk_delete.rs:120-158`, `crates/cleaner/src/recycle.rs:127-158` | Una carpeta candidata solo se compara con la lista protegida ella misma; sus descendientes protegidos (`.git`, `.env*`, `secrets`, perfiles…) se borran o se reciclan con ella. Ej.: `user-temp` con `%TEMP%\proyecto\.git`. | REQ-030 | T13, T14, T15 | cerrado |
| H2 | Importante | `crates/cleaner/src/delete.rs:146-160`, `crates/cleaner/src/recycle.rs:148-157`, `docs/rules/disk-rules-seed.json:245-257` | El candidato de `user-temp` es la propia `%TEMP%`: la Papelera la mueve entera y el borrado definitivo puede borrar la raíz. La nota «solo lo no usado y con más de 1 día» no está implementada. | REQ-028, REQ-068 | T13, T15 | cerrado |
| H3 | Importante | `crates/cleaner/src/recycle.rs:127-130` | Una carpeta con descendientes de nube se manda entera a la Papelera; solo el borrado definitivo los respeta. Sin test. | REQ-033 | T15 | cerrado |
| H4 | Menor | `crates/cleaner/src/unattended.rs:187-190` | Sin historial ni `preview_bytes`, el freno relativo no se aplica. | REQ-068 | T18 | cerrado |
| H5 | Menor | `crates/cleaner/src/ffi/mutex.rs:79` | Mutex con DACL por defecto: otra cuenta de la sesión podría crearlo antes (denegación de servicio). | REQ-078, REQ-072 | T17 | cerrado |
| H6 | Menor | `crates/cleaner/src/verify/mod.rs:327-333` | La comprobación de escritura no cubre `DLLs` de Python. | REQ-077 | T40 | cerrado |

| H7 | Importante | `crates/cleaner/src/verify/package.rs:6-9, 89-139, 230-267` | Los handles con `FILE_SHARE_READ` no impiden crear ficheros nuevos dentro de las carpetas del paquete; código del mismo usuario puede plantar `node_modules\x\index.js` (o `foo.js` delante de `foo\index.js`) entre la verificación y la carga. Rompe la garantía de REQ-074 (riesgo 5 del plan). | REQ-074, REQ-055 | T40 | cerrado |
| H8 | Menor | `crates/cli/src/ffi.rs:132-175`, `crates/cli/src/idle.rs:154-164, 229-234` | `terminate_process` reabre por PID sin volver a comprobar la imagen: reutilización de PID entre listar y terminar. | REQ-072 | T18 | cerrado |

Ronda 2 (mismo día, solo lectura, ficheros no revisados en la ronda 1): sin bloqueantes nuevos; H7 y H8 arriba.
Detalle funcional sin impacto de seguridad: en `scheduled_store.rs`, `X.json` se ordena tras `X.1.json` y
`latest_result` puede devolver el anterior si coinciden en el mismo segundo. Sin revisar: `rules/src/ffi/system.rs`
desde la línea 203 (`sync_roots`, `sync_root_providers`) y si `verify/mod.rs` retiene el JS de entrada lanzado.

### Cierre de H4-H6 (commit `a4b61d1`)

- H4 cerrado: sin referencia, la regla se salta (`SkipKind::NoReference`) si lo planeado supera `brake.min_bytes`;
  por debajo corre, porque el freno no podría saltar y saltarla la dejaría sin historial para siempre.
- H5 cerrado: con `ERROR_ALREADY_EXISTS` se compara el dueño con el SID del usuario o Administradores (proceso
  elevado del mismo usuario); otro dueño da `LockError::ForeignOwner`. Residual aceptado: la sonda `OpenMutexW` de
  `wait-idle` no comprueba el dueño; un `cli-running` ajeno solo hace esperar hasta el plazo, y
  `--kill-on-timeout` solo mata la imagen exacta.
- H6 cerrado: `DLLs` entra en `writable_dirs` de `PythonPip`, con test.

## Revisado y correcto

Revalidación (REQ-031/032), decisión (REQ-050), borrado definitivo por handle, Papelera con comprobación en
`$Recycle.Bin`, plan y motor, entorno del proceso hijo (REQ-077), verificador (`verify/mod.rs`), política
desatendida, `wait-idle` y los `unsafe` de `ffi/dispose.rs`, `shell_recycle.rs`, `file_info.rs`,
`final_path.rs`, `process.rs` y `mutex.rs`.

## No revisado en la ronda 1

`cleaner/src/ffi/{trust,cng,acl}.rs`; `cleaner/src/verify/{package,corepack,acl,hash,known,approvals,final_path}.rs`;
`rules/src/ffi/{links,system}.rs`; `cli/src/ffi.rs` y `cli/src/main.rs`; `cleaner/src/{oplog,scheduled_store,dry_run,env,recycle_bin,lock}.rs`.

### Cierre de H7, H8 y `latest_result` (commit `7705b3d`)

- H7: `Verification.post_check` vuelve a recorrer el paquete (npm, corepack, pip) al acabar el hijo y antes de
  soltar los handles; un fichero nuevo deja `untrusted_after` en `RunOutcome`, `ItemResult::CommandRan` y el oplog.
  No bloquea (la operación ya ocurrió). Pendiente para T28+: que la UI y el CLI muestren ese aviso.
- H8: `terminate_if_image` abre una vez con `QUERY_LIMITED_INFORMATION | TERMINATE`, comprueba la imagen y termina
  con el mismo handle.
- `latest_result`: orden por (sello, número) y numeración siempre creciente dentro del mismo segundo.

Arreglo de H1-H3 en el mismo commit; pendiente de confirmar por la ronda 3. Pendiente para T28+: la UI debe
conocer `contents_moved_to_recycle_bin`.
## Ronda 3 (verificación del arreglo de H1-H3)

H1, H2 y H3 confirmados cerrados (`walk_delete.rs:189-236`, `recycle.rs:263-348`, `delete.rs:162-220`); el modo
desatendido pasa por la misma protección (`cli/src/scheduled.rs:116`, `engine.rs:77-87`). Hallazgos nuevos, todos menores:

| # | Gravedad | Dónde | Qué falla | REQ | Vuelve a | Estado |
|---|---|---|---|---|---|---|
| H9 | Menor | `crates/cli/src/plan.rs:401-466` | `load_plan` toma `rule_root` y `path` del plan guardado sin recalcularlos. | REQ-028, REQ-030 | T18 | cerrado |
| H10 | Menor | `crates/cleaner/src/recycle.rs:227-238`, `walk_delete.rs:89-99` | Entre la comprobación por handle y el movimiento del shell por ruta, algo protegido creado o una carpeta cambiada viaja a la Papelera. | REQ-030, REQ-033 | T15 | residual aceptado (recuperable; mismo usuario) |
| H11 | Menor | `recycle.rs:343-344`, `walk_delete.rs:84, 111` | Recorrido repetido por subcarpeta marcada (n·profundidad) y muchos handles abiertos. | — | T15 | parcial: handles abiertos solo en la cadena actual; sin memoizar (veredictos viejos en el camino destructivo) |
| H12 | Menor | `crates/rules/src/ffi/system.rs:185-210` | Las raíces de `SyncRootManager` fallan en abierto con `REG_EXPAND_SZ`, valores > 4096 B o errores de lectura. | REQ-033 | T13 | cerrado |

Tests recomendados: `.GIT` y nombre 8.3, enlace dentro que apunte a algo protegido, y desatendido de punta a punta.

H9, H11 (parcial) y H12 cerrados en el commit siguiente a `c0e5c13`; tests de `.GIT`, nombre 8.3, enlaces y desatendido de punta a punta añadidos. El aviso de H12 sale por stderr (`spacewise-rules` no tiene logger): decidir en T28+ si se propaga al log.

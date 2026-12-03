# Implementation plan: Spacewise: analizador y limpiador de disco para Windows

## Approach

Monorepo con un workspace de Cargo y una app Tauri 2 (React + TypeScript + Vite) gestionada con pnpm endurecido.
La lógica vive en crates de Rust sin dependencia de Tauri, para probarla con `cargo test` sobre árboles
sintéticos en directorios temporales; la app solo traduce comandos y eventos entre la UI y los crates. El mismo
motor corre sin ventana en `spacewise-cli` (`scan`, `plan`, `clean`, `bench`), que lanzan las tareas programadas del
usuario en el Programador de tareas de Windows; no hay servicio, proceso residente ni inicio automático (REQ-066 a
REQ-072).

Estructura prevista (cada tarea nombra los ficheros que posee; nadie toca los de otra tarea sin pasar por ella):

```
Cargo.toml                 workspace (members: crates/*, src-tauri)
crates/scanner/            volumes, walk, sizing, tree, categorize (motor de escaneo)
crates/rules/              protected, model, load, resolve, matcher (reglas y rutas protegidas)
crates/cleaner/            recycle, delete, revalidate, command, plan, oplog (limpieza)
crates/testkit/            fábrica de árboles sintéticos y guarda de sandbox (solo tests)
crates/scheduler/          Programador de tareas (`ITaskService`) sin Tauri: lo usan la app y el CLI
crates/cli/                binario headless `spacewise-cli`: bench, scan, plan, clean, tasks remove-all
src-tauri/                 app Tauri: ipc, settings, updater, logging, manifiesto, bundle
src/                       UI React: app shell, i18n, features/{drives,explorer,cleanup,settings,scheduled,update}
design/                    dirección visual, maquetas, DESIGN.md, tokens
docs/                      guías es/en; docs/security/ (modelo de amenazas); docs/rules/disk-rules-seed.json
docs/private/              inventario del disco del usuario: en .gitignore, nunca se publica
scripts/                   comprobaciones de CI (versiones, i18n, datos personales, workflows, unsafe)
```

Decisiones de diseño que fijan el plan:

- **Escaneo** (research.md, «Decisiones técnicas»): enumeración nativa por directorio con
  `GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)` sobre un handle del directorio (nunca de los archivos),
  que da `FileId`, atributos, `EndOfFile` y `AllocationSize` en una sola llamada; paralelismo por directorio con
  `rayon` en SSD y modo de pocos hilos con `IncursSeekPenalty`; los reparse points se registran y no se entran;
  hardlinks deduplicados por `(VolumeSerialNumber, FileId)` en un conjunto compartido; `GetCompressedFileSizeW`
  solo como comprobación en tests y como respaldo en volúmenes sin `FileIdExtdDirectoryInfo`; nube por atributos
  (`RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN`, `OFFLINE`), sin abrir el archivo; poda `max(0,5 %, 64 MiB)` y como
  mucho 40 hijos por nodo hacia la UI.
- **Reglas**: el seed `docs/rules/disk-rules-seed.json` se incrusta en el binario con `include_str!`; la
  validación se hace con tipos `serde` estrictos (`deny_unknown_fields`, enums) más comprobaciones propias, en
  `build.rs` (el build falla con un seed inválido) y otra vez en el arranque; no se añade un crate de JSON Schema.
  Las reglas `command` llevan `program` (id de herramienta de la lista permitida) + `argv` (7 ejecutables) o
  `guide_only: true` (14); `command` es solo texto de guía; el esquema no admite `cwd_levels_up`.
  `angular-cache` es una regla `delete` sobre `.angular\cache` (decisión del usuario, plan-review-2): `ng` sale
  de la lista permitida porque lanzaría el `@angular/cli` local del proyecto, que nadie verifica. Las
  herramientas externas se verifican antes de lanzarse (REQ-073 a REQ-076): ruta final con
  `GetFinalPathNameByHandleW`, firma con el publisher esperado o hash, y para las JS y `pip` el paquete completo
  (lista ordenada de rutas con su SHA-256); las JS se lanzan con `node.exe`, nunca por su `.cmd`. El proceso
  hijo recibe un entorno construido con lista blanca y una carpeta de trabajo vacía propia (REQ-077).
- **Corepack** (decisión de la ronda 2, hallazgo 4): si `pnpm` o `yarn` son shims de corepack, no se lanza
  corepack sino el paquete real de su caché por defecto (`%LOCALAPPDATA%\node\corepack\v1\…`), verificado con la
  misma tabla de paquete completo; si no está en la caché o su versión no está en la tabla, «versión
  desconocida», y si es una versión conocida con un fichero que no cuadra, «no confiable», igual que el resto de
  herramientas (REQ-076). Motivo: dejarlos como guía dejaría sin limpiar a quien usa corepack, y lanzar corepack
  metería en la cadena su descarga bajo demanda (red) y su lectura de `packageManager`; verificar la caché
  reutiliza el verificador de paquete completo sin código nuevo de confianza y sin red. Se aparta de la
  recomendación de la sesión en un punto: una versión conocida con un hash que no cuadra es «no confiable» y no
  «versión desconocida», para no abrir una excepción a REQ-076.
- **Limpieza**: Papelera con `IFileOperation` (`FOFX_RECYCLEONDELETE`, sin `FOF_ALLOWUNDO` de respaldo a borrado);
  borrado definitivo solo con la orden explícita de REQ-050, comprobada otra vez en el motor; revalidación por
  handle (`FILE_FLAG_OPEN_REPARSE_POINT` + `GetFinalPathNameByHandleW`) justo antes de cada elemento; comandos con
  `CreateProcessW` sobre un ejecutable de una lista permitida resuelto en `PATH`, sin shell, con entorno de lista
  blanca y carpeta de trabajo neutra; registro JSON Lines por operación; un mutex con nombre por usuario impide
  que la limpieza manual y la programada se solapen (REQ-078); solo se limpia en unidades fijas: las extraíbles y
  USB se escanean pero sus candidatos son informativos (REQ-001, REQ-022).
- **Red**: la única petición sale de `tauri-plugin-updater`, desde Rust, contra GitHub Releases; la CSP deja
  `connect-src ipc: http://ipc.localhost` (sin GitHub) y el resto del código no tiene cliente HTTP.
- **Diseño**: la UI no se implementa hasta que el usuario aprueba la dirección visual (T25, marca `design/APPROVED`); los gráficos siguen
  la skill `dataviz`; el cierre pasa por `impeccable-finish-reviewer`.

Agentes: cada tarea indica el modelo propuesto y su motivo; el esfuerzo nunca supera el de la sesión principal.
Los comandos pesados (builds, tests, `tsc`, installs, navegador headless) van de uno en uno con
`bash ~/.claude/scripts/pesado.sh <comando>` y `vitest`/`jest` con `--maxWorkers=2`.

## Ordered tasks

<!-- One checklist item per task: "- [ ] T<n> — title (REQ-NNN, ...)". Close it with [x]; drop it with
"- [-] T<n> ... dropped: <reason>". Every requirement needs at least one task that is not dropped. -->

### Fase 0 — Andamiaje, utilidades de test y modelo de amenazas

- [x] T1 — Andamiaje del repo: Tauri 2 + React + TS + Vite, workspace de Cargo, pnpm endurecido, licencia MIT, módulos declarados de antemano y sin datos personales antes del primer commit (REQ-036, REQ-039, REQ-047, REQ-051, REQ-059, REQ-061)
  - Files or modules: `Cargo.toml` (workspace, `[workspace.dependencies]` con todas las versiones exactas `=x.y.z`, `[workspace.lints]` con `unsafe_code = "forbid"` y `clippy::unwrap_used`/`expect_used` en `deny`), `Cargo.lock`, `rust-toolchain.toml`, `.cargo/config.toml` (`/guard:cf`, `/DYNAMICBASE`, `/HIGHENTROPYVA` para el target MSVC), `crates/{scanner,rules,cleaner,testkit,scheduler,cli}/Cargo.toml` + `src/lib.rs`/`main.rs` **con todos los `mod` ya declarados** (ficheros vacíos con `//! TODO(Tn)`; el módulo `ffi` es el único con `#![allow(unsafe_code)]`) para que las tareas paralelas no choquen en `lib.rs`, `src-tauri/` (`Cargo.toml`, `tauri.conf.json`, `build.rs`, `capabilities/` vacío de plugins, manifiesto `asInvoker`), `package.json` (`packageManager` fijado, `"license": "MIT"`, versiones exactas), `pnpm-workspace.yaml` (`ignoreScripts: true`, `minimumReleaseAge: 1440`, `allowBuilds: {}` explícito y vacío, `verifyStoreIntegrity: true`, `saveExact: true`), `.npmrc` (solo registro), `vite.config.ts`, `tsconfig*.json`, `index.html`, `src/main.tsx` mínimo, `eslint.config.js`, `.prettierrc`, `rustfmt.toml`, `clippy.toml`, `vitest.config.ts`, `LICENSE`, `.gitignore` (ya creado en la ronda 1 del plan con `docs/private/`; T1 lo completa), `.gitattributes`.
  - Verification: `pnpm install --frozen-lockfile` sin scripts de ciclo de vida y `pnpm vite build` en verde con `allowBuilds: {}` (esbuild usa su binario sin script de instalación; si no, se añade solo `esbuild: true` y se anota en la tabla de dependencias); `cargo build --workspace`; `pnpm tauri dev` abre una ventana vacía; los cinco comandos de proyecto corren en verde sobre el andamiaje; cada dependencia directa con su puntuación de Socket ≥ 0,7 apuntada en la tabla de este plan antes de añadirla; **antes del primer commit**: `git check-ignore docs/private/disk-inventory.md` lo ignora, `git grep -nI -i` de `C:\Users\` y del nombre de usuario real sobre lo que se va a versionar solo da `%USERPROFILE%` o `<user>`, y Gitleaks sin hallazgos (REQ-051).
  - Depends on: none
  - Agent: Sonnet `medium` (implementación con plan claro; muchas piezas de configuración).

- [x] T2 — Comprobaciones de calidad, cadena de suministro y CI: versiones exactas, paridad i18n, datos personales, escaneo de secretos, auditoría de dependencias, Actions fijadas por SHA (REQ-037, REQ-047, REQ-051, REQ-061, REQ-063)
  - Files or modules: `scripts/check-exact-versions.mjs` (falla con `^`/`~`/`*` en `package.json` y con versiones no `=` en `[workspace.dependencies]`), `scripts/check-i18n-keys.mjs` (mismas claves en `src/i18n/es.json` y `en.json`), `scripts/check-personal-paths.mjs` (falla si un fichero versionado contiene `C:\Users\<nombre>` o `C:/Users/<nombre>` con un nombre que no sea `%USERPROFILE%`, `<user>` ni `Public`/`Default`), `scripts/check-workflows.mjs` (falla si un `uses:` no está fijado por SHA de 40 caracteres, si un workflow no declara `permissions:` o si pide escritura un job que no sea el de release ni el de la tabla de hashes de T41), `scripts/check-unsafe.mjs` (cero `unsafe` fuera de los módulos `ffi`), `deny.toml` (`cargo-deny`: advisories, licencias compatibles con MIT, fuentes solo crates.io), `.gitleaks.toml`, `.github/workflows/ci.yml` (`permissions: contents: read`; disparadores `push`, `pull_request` y `workflow_dispatch`, este último para lanzar la CI a mano sobre la rama del PR de la tabla, que abre `GITHUB_TOKEN` y no dispara CI; `pnpm install --frozen-lockfile`, `pnpm exec playwright install --with-deps chromium`, fmt, clippy con `-D clippy::unwrap_used -D clippy::expect_used`, eslint, tsc, cargo test, vitest, `cargo deny check`, `pnpm audit --audit-level=moderate`, los scripts; runner `windows-latest`; Actions fijadas por SHA).
  - Verification: cada script falla con su fixture (`^1.0.0`, clave i18n que falta, una ruta de perfil con un nombre inventado, `uses: actions/checkout@v4`, un job de CI con `contents: write`, `unsafe` fuera de `ffi`) y pasa sobre el repo; Gitleaks, `cargo deny check` y `pnpm audit` en verde.
  - Depends on: T1
  - Agent: Haiku `medium` (scripts mecánicos con criterio ya decidido).

- [x] T3 — Crate `testkit` compartido: fábrica de árboles sintéticos y guarda de sandbox (REQ-003, REQ-008, REQ-009, REQ-030)
  - Files or modules: `crates/testkit/src/tree.rs` (árboles en `tempfile` con junctions por `FSCTL_SET_REPARSE_POINT`, symlinks si el modo desarrollador lo permite, hardlinks, sparse, comprimidos por `FSCTL_SET_COMPRESSION`, ACL que deniega `FILE_LIST_DIRECTORY`, rutas de más de 260 y de más de 32 767 caracteres, atributos de nube simulados), `crates/testkit/src/sandbox.rs` (guarda activada con la feature `sandbox`: toda operación destructiva del motor pasa por un `SandboxRoot` y **entra en pánico** si la ruta final no está bajo el `TempDir`; la usan `cleaner`, `src-tauri` y `cli` en sus tests), `crates/testkit/src/env.rs` (entorno simulado: variables y raíz inyectables, nunca el `%USERPROFILE%` real). Sin módulo de VHD: crear y montar un VHD pide admin, así que la prueba de la cuota de la Papelera es manual en T39 (plan-review-2, hallazgo 13).
  - Verification: tests propios de la fábrica (cada tipo de nodo se crea y se reconoce); test de que la guarda entra en pánico con una ruta fuera del `TempDir` y con un junction que sale de él.
  - Depends on: T1
  - Agent: Sonnet `medium`.

- [x] T4 — Modelo de amenazas escrito antes del puente IPC (REQ-055)
  - Files or modules: `docs/security/threat-model.md` y `docs/security/threat-model.en.md`: activos, fronteras (WebView ↔ IPC ↔ motor, updater, instalador, sistema de archivos), atacantes (nombre de archivo malicioso, proceso local sin admin, release o dependencia comprometida, red, herramienta externa manipulada o suplantada en el `PATH`), alcance honesto de la verificación de herramientas (protege de herramientas manipuladas o suplantadas, no de un atacante que ya ejecuta código con el usuario), amenazas STRIDE por frontera con su mitigación, su REQ y su tarea; decisión sobre el patrón `isolation` de Tauri (REQ-057); riesgos residuales de REQ-055 y REQ-077 (configuración de usuario de cada herramienta, biblioteca estándar de Python y DLL del SDK de .NET sin verificar); vías de inyección del proceso hijo del hallazgo 2 de plan-review-2, cada una con su mitigación.
  - Verification: review: cada frontera y cada atacante tienen al menos una amenaza con mitigación, REQ y tarea; las amenazas sin mitigación se suben a la sesión principal antes de T20.
  - Depends on: none (solo lectura de spec y plan; puede empezar con T1)
  - Agent: Opus `medium` (seguridad y diseño).

### Fase 1 — Motor de escaneo (`crates/scanner`)

- [x] T5 — Enumeración de unidades y estrategia por tipo de disco (REQ-001, REQ-006)
  - Files or modules: `crates/scanner/src/volumes.rs` (unidades `DRIVE_FIXED` y `DRIVE_REMOVABLE` con letra; clase `Fixed` o `Removable` según `GetDriveTypeW` y el `BusType` de `IOCTL_STORAGE_QUERY_PROPERTY`: un `DRIVE_FIXED` con bus USB es `Removable`; fuera `DRIVE_REMOTE`, `DRIVE_CDROM` y `DRIVE_RAMDISK`; la clase viaja con cada volumen hasta T13, T14 y la UI), `crates/scanner/src/strategy.rs`, sus tests.
  - Verification: test de integración contra `GetLogicalDrives`/`GetDriveTypeW` (unidades fijas y extraíbles con letra, C: primero, capacidad y libre de `GetDiskFreeSpaceExW`); test unitario de la clasificación con tipo y bus simulados (`DRIVE_FIXED` NVMe → `Fixed`; `DRIVE_FIXED` USB y `DRIVE_REMOVABLE` → `Removable`; red, CD y RAM → fuera); test unitario de la selección de estrategia con el resultado de `IOCTL_STORAGE_QUERY_PROPERTY` simulado (trait inyectable).
  - Depends on: T1
  - Agent: Sonnet `medium`.

- [x] T6 — Recorrido paralelo que decide por etiqueta de reparse point, con «sin acceso», rutas largas, límites ante árboles patológicos, progreso y cancelación (REQ-002, REQ-003, REQ-004, REQ-005, REQ-061)
  - Files or modules: `crates/scanner/src/walk.rs`, `crates/scanner/src/ffi/enum.rs` (`GetFileInformationByHandleEx` con `FileIdExtdDirectoryInfo`; único sitio con `unsafe` del crate), `crates/scanner/src/reparse.rs` (`IsReparseTagNameSurrogate` → no se entra; `APPEXECLINK` → no se entra; `IO_REPARSE_TAG_CLOUD_*` → REQ-010; carpeta con `RECALL_ON_OPEN` → no se entra), `crates/scanner/src/entry.rs` (tipo `RawEntry`), `crates/scanner/src/progress.rs`, `crates/scanner/src/cancel.rs`, `crates/scanner/tests/walk_*.rs` (con `testkit`).
  - Verification: tests de REQ-002 (archivo bloqueado en exclusiva; review: ningún `CreateFileW` con `GENERIC_READ`/`FILE_READ_DATA` sobre archivos), REQ-003 (junction y symlink hacia 100 MiB, junction en bucle y un `APPEXECLINK` simulado: total sin esos 100 MiB y escaneo termina; carpeta con `RECALL_ON_OPEN` no se abre), REQ-004 (carpeta con ACL denegada → nodo `AccessDenied`), REQ-005 (eventos de progreso ≥ 1/s con reloj inyectado; cancelación → hilos fuera en < 2 s), REQ-061 (ruta > 32 767 caracteres y 1 000 niveles: termina y marca el nodo truncado; ningún `unwrap` en el crate).
  - Depends on: T1, T3
  - Agent: Opus `medium` (núcleo del motor: concurrencia, FFI de Win32 y seguridad frente a reparse points).

- [x] T7 — Tamaños: lógico y en disco, comprimidos y sparse, hardlinks por `FileId`, archivos de nube (REQ-007, REQ-008, REQ-009, REQ-010)
  - Files or modules: `crates/scanner/src/sizing.rs`, `crates/scanner/src/hardlinks.rs` (atribución determinista: primera ruta en orden ordinal), `crates/scanner/src/cloud.rs`, `crates/scanner/tests/sizing_*.rs`.
  - Verification: tests de REQ-007 (1 byte y 10 MiB frente a `GetCompressedFileSizeW`), REQ-008 (50 MiB con 4 hardlinks suma 50 MiB, las demás rutas 0 B con marca `Hardlink`, misma atribución en dos escaneos), REQ-009 (sparse de 1 GiB con 1 MiB escrito; comprimido con `FSCTL_SET_COMPRESSION`, ±1 clúster), REQ-010 (clasificación por atributos con valores simulados; ningún `CreateFileW` sobre archivos de nube); volumen sin `FileId` estable → sin deduplicar y bandera `HardlinksNotDeduplicated`. **Plan B** si el `AllocationSize` de la enumeración no cuadra con `GetCompressedFileSizeW` en los comprimidos: se consulta `GetCompressedFileSizeW` solo para los archivos con `FILE_ATTRIBUTE_COMPRESSED` o `SPARSE_FILE` y se anota el coste en T9.
  - Depends on: T6
  - Agent: Sonnet `medium`.

- [x] T8 — Modelo de árbol compacto (arena de nombres, índices `u32`), poda, categorías y serialización hacia la UI (REQ-011, REQ-012, REQ-013, REQ-014, REQ-041)
  - Files or modules: `crates/scanner/src/tree.rs` (nodos en `Vec` con índices `u32` y nombres en una arena de `u16`), `crates/scanner/src/prune.rs`, `crates/scanner/src/categorize.rs` (Sistema, Aplicaciones, Juegos, Desarrollo, Archivos personales, Temporales y cachés, Nube, Otros, Sistema y no contabilizado, Libre), `crates/scanner/src/view.rs` (DTO `serde` hacia la UI), tests.
  - Verification: test de REQ-012 (1 GiB con 200 hijos pequeños y 3 grandes → 3 + «otros» con recuento y suma), REQ-013 (500 hijos grandes → 40 + «otros»), REQ-011 (agregador con datos simulados: categorías + libre = capacidad; diferencia → «Sistema y no contabilizado»), snapshot del JSON del DTO; test de tamaño: 1 M nodos sintéticos ocupan < 200 MB.
  - Depends on: T7
  - Agent: Sonnet `medium`.

- [x] T9 — **Puerta de rendimiento**: CLI `spacewise-cli bench` y medida en el C: real, solo lectura, antes de la UI (REQ-040, REQ-041, REQ-042, REQ-043)
  - Files or modules: `crates/cli/src/main.rs` y `crates/cli/src/bench.rs` (binario `spacewise-cli`; T9 solo crea el subcomando `bench`, T18 añade `scan`, `plan` y `clean`; `bench` imprime en JSON tiempo, entradas, `PeakWorkingSetSize` y la marca del primer evento de progreso; sin ninguna operación de escritura), `verification.md` (resultado de la puerta).
  - Verification: `spacewise-cli bench <ruta>` sobre un árbol temporal imprime los cuatro campos; después, con la máquina tranquila y `pesado.sh`, tres ejecuciones sobre el C: y el D: reales (caliente; la fría se repite en T39) contra 5 min/2 min/2 min, 1 GB y 3 s. **Puerta de seguir o parar**: si C: no llega a la meta, se implementa el fallback sin admin `NtQueryDirectoryFile` con buffer grande (≥ 256 KB) y ajuste del número de hilos, y se vuelve a medir; si aun así no llega, **la tarea se para** y la sesión principal renegocia la meta con el usuario (adelantar la lectura de la MFT exige admin y choca con REQ-036). Las fases de UI no empiezan hasta que la puerta esté resuelta.
  - Depends on: T8
  - Agent: Sonnet `medium` para el binario y el fallback; la medida en la máquina real, la sesión principal.

### Fase 2 — Reglas y rutas protegidas (`crates/rules`)

- [x] T10 — Lista de rutas protegidas compilada en el binario, normalización y raíces de sincronización (REQ-018, REQ-030, REQ-031, REQ-033)
  - Files or modules: `crates/rules/src/protected.rs` (unión de research-state-of-art §4.1 y del §6 del inventario privado `docs/private/disk-inventory.md`, **expresada con variables de entorno y carpetas conocidas**, nunca con rutas literales del usuario; OneDrive y Google Drive resueltos desde el entorno y el registro de solo lectura; raíces de `SyncRootManager` leídas de `HKLM\...\SyncRootManager` en solo lectura), `crates/rules/src/normalize.rs` (misma normalización que la salida de `GetFinalPathNameByHandleW`: sin `\\?\`, 8.3 expandidos, mayúsculas con la tabla `$UpCase` del volumen vía `CompareStringOrdinal(..., TRUE)`, sin puntos ni espacios finales, rechazo de `:` de ADS), tests.
  - Verification: test que recorre la lista y comprueba `is_protected` para cada ruta y sus descendientes, con mayúsculas/minúsculas, prefijo `\\?\`, nombres cortos 8.3, punto final y `:stream`; test con una raíz de sincronización simulada; review: sin ajuste ni fichero que la amplíe o reduzca en tiempo de ejecución y sin literales `C:\Users\…`.
  - Depends on: T1
  - Agent: Sonnet `medium`.

- [x] T11 — Carga y validación de las reglas del seed: esquema en `build.rs`, comandos estructurados y límites (REQ-019, REQ-035, REQ-038, REQ-062)
  - Files or modules: `crates/rules/src/model.rs` (tipos `serde` con enums `Risk::{Safe,Review,Dangerous}` desde `seguro`/`revisar`/`peligroso`, `Method`, `program: Option<ToolId>` (id de la lista permitida), `argv: Option<Vec<String>>`, `guide_only: bool`, nombres y notas es/en; sin `cwd_levels_up`: `deny_unknown_fields` lo rechaza), `crates/rules/build.rs` (valida el seed al compilar: `method=command` exige `program` (id de la lista permitida de T16, ya sin `ng`) + `argv` válidos, o `guide_only: true`, nunca ambos; tamaño ≤ 1 MB, ≤ 500 reglas, longitudes máximas; el build falla con el id de la regla), `crates/rules/src/load.rs` (`include_str!` del seed, misma validación en el arranque, regla inválida → `Disabled { reason }`), `crates/rules/tests/seed.rs`.
  - Verification: test con el seed real (47 válidas; 7 con `program`/`argv` y 14 `guide_only`, recuento revalidado con script en la ronda 2) y con un seed con una regla rota (46 activas + 1 con motivo); test de `build.rs` con una regla `command` sin `program` ni `guide_only`, con otra que lleva `cwd_levels_up` y con otra con `program: "ng"` → falla el build con su id; seed de 2 MB → rechazado; test de que `winsxs` y cualquier regla sobre el registro quedan solo informativas.
  - Depends on: T1
  - Agent: Sonnet `medium`.

- [x] T12 — Resolución de variables y marcadores, semántica de patrones y validación de raíces (REQ-020)
  - Files or modules: `crates/rules/src/resolve.rs` (variables de entorno inyectadas, `{Projects}`, `{DriveD}`, `{SteamLibrary}` desde `libraryfolders.vdf`, valor configurado que manda sobre el detectado; raíz fija absoluta con ≥ 2 componentes, no raíz de unidad, no perfil ni su padre, no antecesora de una ruta protegida de T10), `crates/rules/src/pattern.rs` (`*` dentro de un componente, `{Nombre}` solo de la lista cerrada, otras llaves literales, sin `**`, `?` ni `{a,b}`), `crates/rules/src/detect.rs`, tests.
  - Verification: test del resolvedor con entorno simulado: con y sin `{SteamLibrary}`, con valor configurado, con ruta detectada que ya no existe → regla desactivada con motivo y cómo activarla; `%LOCALAPPDATA%` vacío, `{Projects}` = `C:\`, `{DriveD}` = `%USERPROFILE%` y un valor antecesor de una ruta protegida → desactivadas con motivo; matcher: `*` no cruza `\`, `{*}` de WSL es literal.
  - Depends on: T10, T11
  - Agent: Sonnet `medium`.

- [x] T13 — Candidatos, estimación real liberable, accionabilidad, preselección y elegibilidad del borrado definitivo (REQ-015, REQ-021, REQ-022, REQ-023, REQ-025, REQ-050)
  - Files or modules: `crates/rules/src/matcher.rs`, `crates/rules/src/estimate.rs` (número de enlaces abriendo solo los candidatos con `FILE_READ_ATTRIBUTES | FILE_FLAG_OPEN_REPARSE_POINT` en `ffi/links.rs`, saltando los de nube), `crates/rules/src/policy.rs` (ejecutable, guía o informativa; todo candidato de un volumen `Removable` (T5) es informativo; preselección solo `seguro`; `permanent_delete_allowed = method ∈ {Delete, Recycle} && risk == Safe && regenerates && volumen Fixed`, calculado desde el seed incrustado por id de regla), `crates/rules/src/manifest.rs` (manifiesto exigido por regla de proyecto: `package.json` para `node_modules`, `angular.json` junto a `.angular` para `angular-cache`), tests.
  - Verification: tests de REQ-021 (100 MiB con hardlinks fuera de la raíz escaneada → 0 B; sin hardlinks externos → 100 MiB; ningún archivo de nube abierto), REQ-022 (seed real, recuento revalidado con script en la ronda 2: 30 accionables = 25 ejecutables (18 `delete`/`recycle` + 7 `command`) + 5 guía, y 17 informativas; los mismos candidatos en un volumen `Removable` → todos informativos), REQ-023 (preselección), REQ-025 (`node_modules` con y sin `package.json`; `.angular\cache` con y sin `angular.json`), REQ-050 (exactamente las 14 reglas accionables `delete`/`recycle` con `seguro` + `regenerates` admiten borrado definitivo; las 5 `command` ejecutables con `seguro` + `regenerates` no lo ofrecen; de las 26 reglas del seed con `seguro` + `regenerates`, las otras 7 son `command` de guía o requieren admin), REQ-015 (orden por espacio recuperable); nada protegido entra como candidato.
  - Depends on: T8, T10, T12
  - Agent: Sonnet `medium`.

### Fase 3 — Limpiador (`crates/cleaner`)

- [x] T14 — Revalidación y decisión justo antes de cada elemento (REQ-030, REQ-031, REQ-032, REQ-033, REQ-050)
  - Files or modules: `crates/cleaner/src/revalidate.rs` (handle con `FILE_FLAG_OPEN_REPARSE_POINT`, `GetFinalPathNameByHandleW` normalizada con `rules::normalize`, ningún componente reparse, `(VolumeSerial, FileId)` igual al de la vista previa, mismo volumen que la raíz de la regla y de clase `Fixed` (T5) en el momento de borrar, dentro de la raíz, fuera de la lista protegida), `crates/cleaner/src/decide.rs` (función pura que decide `Recycle`/`PermanentDelete`/`Skip(motivo)`/`Rejected` con la regla buscada por id en el seed incrustado), `crates/cleaner/src/walk_delete.rs` (nunca entra en junctions/symlinks; salta nube; una carpeta con descendientes de nube se recorre y no se recicla entera; `InUse`), `crates/cleaner/src/ffi/` (único `unsafe` del crate), tests con `testkit` y la guarda de sandbox.
  - Verification: tests de REQ-030 (el motor rechaza cada ruta de la lista; con la función de decisión, sin intentar borrar rutas reales), REQ-031 (carpeta candidata sustituida por un junction → se salta y el destino queda intacto; archivo sustituido por otro con otro `FileId` → se salta; carpeta montada de otro volumen bajo la raíz → se salta; volumen de clase `Removable` simulado → `Rejected` y árbol intacto), REQ-032 (junction interno hacia carpeta externa → la externa sigue completa), REQ-033 (atributos de nube simulados → intactos y registrados como saltados; carpeta con un descendiente de nube → solo se borran los locales), REQ-050 (orden de borrado definitivo para regla `revisar` → `Rejected`, árbol intacto).
  - Depends on: T3, T10, T11, T13
  - Nota (2026-12-02): los dos tests de `walk_delete.rs` (descendiente de nube en REQ-033 y recorrido completo con junction interno en REQ-032) pasan a T15, que es quien escribe ese fichero.
  - Agent: Opus `medium` (camino destructivo y crítico para la seguridad).

- [x] T15 — Papelera con `IFileOperation` sin borrado silencioso y borrado definitivo sobre el mismo handle (REQ-028, REQ-031, REQ-050)
  - Files or modules: `crates/cleaner/src/recycle.rs` (COM en hilo STA propio con cola; `FOFX_RECYCLEONDELETE` + `IFileOperationProgressSink` que cancela el elemento si Windows va a borrarlo para siempre por superar la cuota, o `FOF_WANTNUKEWARNING` con «no» automático → `NotRecycled`), `crates/cleaner/src/delete.rs` (borrado definitivo de archivos con `FileDispositionInfoEx` + `FILE_DISPOSITION_FLAG_POSIX_SEMANTICS` sobre el handle revalidado; carpetas con recorrido propio de `walk_delete`; rechaza con `Rejected` si la decisión no es `PermanentDelete`), tests.
  - Verification: tests de REQ-028 (archivo enviado aparece en la Papelera; fallo de reciclado simulado → `NotRecycled` y el archivo sigue; el `IFileOperationProgressSink` recibe el aviso de «demasiado grande para la Papelera» simulado → cancela el elemento y queda `NotRecycled`; la prueba real con un VHD y la cuota al mínimo pide admin y va siempre a la prueba manual de T39), REQ-031 (el handle usado para borrar es el revalidado), REQ-050 (`Rejected` sin tocar el árbol).
  - Depends on: T14
  - Agent: Opus `medium` (camino destructivo).

- [x] T16 — Ejecutor de comandos: lista permitida con forma de lanzamiento por herramienta, búsqueda propia en directorios absolutos del `PATH`, herramientas JS con `node.exe`, entorno de lista blanca y carpeta de trabajo neutra, sin shell, sin handles heredados, sin consola y con tiempo máximo (REQ-024, REQ-074, REQ-077)
  - Files or modules: `crates/cleaner/src/command.rs` (lista permitida compilada con la forma de lanzar cada herramienta: `.exe` directo para `uv`, `dotnet`, `cargo-cache` y `pnpm` autónomo; `python.exe -I -S -B -X pycache_prefix=<carpeta vacía propia> -c <código fijo>` con `SPACEWISE_PIP_SITE` para `pip`; `node.exe` + JS de entrada para `npm` (`node_modules\npm\bin\npm-cli.js`), `pnpm` (`node_modules\pnpm\bin\pnpm.cjs`) y `yarn` (`node_modules\yarn\bin\yarn.js`), resueltos desde la carpeta final de `node.exe` o la carpeta global de npm del `PATH` sin leer los `.cmd`; `ng` ya no está en la lista; búsqueda propia: solo entradas absolutas del `PATH`, sin vacías ni relativas, nunca el directorio actual ni el de la app, nunca `.cmd`/`.bat`/`.ps1`; `CreateProcessW` con `bInheritHandles` limitado a `stdin` nulo y las tuberías de salida (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), `CREATE_NO_WINDOW`; tiempo máximo con kill; herramienta ausente → guía; la vista previa recibe ruta absoluta del ejecutable y del JS, línea exacta y estado de verificación de T40), `crates/cleaner/src/child_env.rs` (REQ-077: bloque de entorno construido desde cero con la lista blanca por herramienta y los valores fijos `YARN_IGNORE_PATH=1` y `npm_config_manage_package_manager_versions=false`, pasado a `CreateProcessW` con `CREATE_UNICODE_ENVIRONMENT`; `PATH` del hijo = carpeta final de la herramienta + `%SystemRoot%\System32`; carpeta de trabajo `%LOCALAPPDATA%\Spacewise\run\<uuid>\` vacía, creada por lanzamiento y borrada al terminar; comprobación de `global.json` en las antecesoras antes de `dotnet`), `crates/cleaner/tests/command.rs`, `crates/cleaner/tests/child_env.rs`, `crates/cleaner/tests/fixtures/fake-tool/` (ejecutable falso compilado en el test que vuelca su argv, su entorno y su carpeta de trabajo). Al cerrar T16, `command.rs` pasa a T40, que integra en él el verificador (plan-review-2, hallazgo 13).
  - Verification: test con el ejecutable falso como `uv.exe` en un `PATH` temporal (argv exacto, sin shell, sin ventana, sin handles heredados); `node.exe` falso + `npm-cli.js` en una instalación simulada → se lanza `node.exe <ruta>\npm-cli.js cache clean --force`; solo un `npm.cmd` falso → nunca se lanza; `uv.exe` solo en el directorio actual o en una entrada relativa del `PATH` → no se ejecuta; programa fuera de la lista permitida (también `ng`) → `Rejected`; tiempo máximo → proceso matado, código y stderr registrados; REQ-077: un test por variable puesta en el proceso padre (`NODE_OPTIONS=--require x.js`, `NODE_PATH`, `npm_config_userconfig`, `DOTNET_STARTUP_HOOKS`, `DOTNET_ROOT`, `COREPACK_HOME`, `PYTHONPATH`, `PYTHONSTARTUP`) → no llega al hijo; `PATH` del hijo exactamente el filtrado; carpeta de trabajo = la vacía propia y desaparece al terminar; un `.yarnrc` con `yarn-path` y un `package.json` con `packageManager` en la carpeta del proceso padre → el hijo no los ve; `global.json` en una antecesora simulada → `nuget-cache` saltada con motivo; línea de `pip` con `-I -S -B -X pycache_prefix=…` y el `-c` fijo, y con un `python.exe` real (si lo hay en CI; si no, ignorado con motivo) un `.pth` y un `sitecustomize.py` de prueba no se ejecutan; review: ningún camino invoca `cmd.exe` ni `powershell.exe` ni hereda el entorno.
  - Depends on: T3, T11
  - Agent: Sonnet `medium`.

- [x] T41 — Tabla incrustada de hashes conocidos de herramientas externas, con paquete completo y lista de versiones fijada, y script de CI que la genera (REQ-063, REQ-074, REQ-075)
  - Files or modules: `scripts/known-tools/versions.json` (lista fijada y versionada: herramienta, versión, URL oficial e integridad esperada), `scripts/known-tools/propose.mjs` (consulta los registros y propone versiones nuevas para `versions.json`: solo las publicadas hace al menos 7 días según el campo `time` del registro npm, la fecha de subida de PyPI o la de la release oficial; por defecto hasta las 10 últimas de cada rama mantenida), `scripts/known-tools/update.mjs` (solo módulos de Node incorporados, sin dependencias nuevas: descarga solo las versiones de `versions.json` (nunca «la última») de `npm`, `pnpm` y `yarn` (tarballs del registro npm), `pip` (wheel de PyPI) y `uv` y `pnpm` autónomo (releases oficiales); verifica el `sha512` del registro o los checksums publicados; para cada paquete escribe la lista ordenada de rutas relativas con el SHA-256 de cada fichero del tarball o del wheel (paquete completo, REQ-074), y para los `.exe` sin firma su SHA-256; escribe la tabla con orden y formato canónicos; modo `--check` que regenera y compara byte a byte con la tabla versionada), `crates/cleaner/data/known-tools.json` (tabla generada; versionada), `crates/cleaner/build.rs` (incrusta y valida la tabla), `.github/workflows/known-tools.yml` (Actions fijadas por SHA; `permissions: contents: read` a nivel de workflow y `contents: write` + `pull-requests: write` solo en el job que abre el PR; ejecuta `propose.mjs` y `update.mjs` y abre un PR con el diff de `versions.json` y de la tabla; nunca activa auto-merge: lo revisa y fusiona una persona; como el PR abierto con `GITHUB_TOKEN` no dispara CI, la descripción del PR recuerda lanzar `ci.yml` a mano con `workflow_dispatch` sobre su rama antes de fusionar). `cargo-cache` no entra en la tabla: instalado con `cargo install` se compila en local, no tiene hash publicable y siempre sale «versión desconocida» (lo explica la guía de T36). Tamaño de la tabla (ronda 3, hallazgo 7): `update.mjs` internea los hashes: una lista única de SHA-256 distintos y, por paquete, rutas con el índice del hash (los ficheros idénticos entre versiones cuestan un índice, no 32 bytes otra vez), X si `known-tools.json` supera un tope de 2 MiB (constante en `build.rs`, revisable con el PR que lo suba).
  - Verification: (ronda 3) un test del script con dos versiones que comparten ficheros: la tabla guarda cada hash una sola vez y `--check` sigue siendo determinista; `build.rs` con una tabla de prueba de más de 2 MiB falla con un mensaje claro; el script contra un registro simulado local: tarball con `sha512` que no cuadra → falla sin escribir; datos válidos → tabla determinista (dos ejecuciones, mismo fichero); `propose.mjs` con una versión publicada hace 3 días → no la propone, y con una de hace 8 días → sí; `update.mjs --check` con una tabla versionada distinta → falla; la tabla trae la lista completa de ficheros de cada paquete; `build.rs` rechaza una tabla mal formada; `scripts/check-workflows.mjs` acepta los permisos del job del PR y no otros; review: sin auto-merge en `known-tools.yml` y la app no tiene cliente HTTP para esto.
  - Depends on: T2
  - Agent: Sonnet `medium` (script con criterio ya decidido; toca la cadena de suministro).

- [x] T40 — Verificador de herramientas externas en el ejecutor: ruta final, Authenticode con publisher esperado y revocación, paquete completo por versión, corepack y tres estados (REQ-073, REQ-074, REQ-076)
  - Files or modules: `crates/cleaner/src/verify/mod.rs` (trait `ToolVerifier`; estados `Verified`, `UnknownVersion { path, sha256, reason }`, `Untrusted { reason }`), `crates/cleaner/src/verify/final_path.rs` (abre el `.exe` hallado sin compartir escritura y resuelve su ruta final con `GetFinalPathNameByHandleW`: un enlace o junction del `PATH` como `C:\nvm4w\nodejs` se verifica y se lanza por su destino; el mismo handle sigue abierto hasta lanzar), `crates/cleaner/src/ffi/trust.rs` (`WinVerifyTrust` con `WTD_REVOKE_WHOLECHAIN` y `WTD_CACHE_ONLY_URL_RETRIEVAL`, extracción del firmante con `WTHelperProvDataFromStateData`/`CertGetNameStringW`; `CERT_E_REVOCATION_FAILURE`, `CRYPT_E_REVOCATION_OFFLINE` o `CRYPT_E_NO_REVOCATION_CHECK` con firma y publisher correctos → `UnknownVersion { reason: RevocationUnchecked }`, decisión de la sesión, hallazgo 10), `crates/cleaner/src/verify/hash.rs` (SHA-256 con CNG `BCryptHash`, sin crate nuevo; lectura del fichero abierto sin compartir escritura para que no cambie entre hash y lanzamiento), `crates/cleaner/src/verify/package.rs` (recorre la carpeta del paquete sin seguir reparse points, lee la versión de `package.json` o de `pip-<versión>.dist-info`, calcula la lista ordenada de rutas relativas con su SHA-256 y la compara con la de la tabla: fichero de más, de menos o con otro hash → `Untrusted`; reparse point dentro → `Untrusted`; versión fuera de la tabla → `UnknownVersion`; en `pip` se excluyen solo los `__pycache__`, que REQ-077 nunca deja leer), `crates/cleaner/src/verify/corepack.rs` (detecta el shim de corepack (la carpeta de `node.exe` tiene `node_modules\corepack` y no el paquete real), lee `%LOCALAPPDATA%\node\corepack\lastKnownGood.json` con límite de tamaño y valida la versión, y verifica `…\corepack\v1\<herramienta>\<versión>\` con `package.rs`; sin paquete en la caché o versión fuera de la tabla → `UnknownVersion`; corepack nunca se lanza), `crates/cleaner/src/verify/publishers.rs` (publisher esperado por herramienta), `crates/cleaner/src/verify/approvals.rs` (confirmaciones manuales de «versión desconocida» guardadas por SHA-256 en `%LOCALAPPDATA%\Spacewise\`); integración en `command.rs`, que T16 le cede al cerrarse: «no confiable» nunca se lanza; «versión desconocida» pide confirmación en manual (con ruta, hash y motivo) y se salta en desatendido; estado, motivo y hash al registro de operaciones. Para el hash de un paquete, el «SHA-256» que se muestra y se aprueba es el de su lista canónica. Ronda 3: `crates/cleaner/src/verify/acl.rs` (comprobación de escritura del usuario actual con `GetEffectiveRightsFromAcl`/`AccessCheck` sobre la carpeta final de la herramienta y, para `python.exe` y `dotnet.exe`, sobre su `Lib\` o `sdk\`; escribible → «versión desconocida» con el motivo, REQ-074 y REQ-077); en `package.rs`, lista cerrada de extras (`.corepack` de hasta 4 KiB solo en paquetes de la caché de corepack) y handles abiertos con `FILE_SHARE_READ` hasta que acaba el hijo (`command.rs` los retiene); en `command.rs`, comprobación de `.npmrc`, `package.json` con `packageManager`, `pnpm-workspace.yaml`, `.yarnrc` y `.yarnrc.yml` en todas las carpetas antecesoras hasta la raíz (excepto el `.npmrc` de `%USERPROFILE%`) y `sys.path.append` en el `-c` fijo de `pip`.
  - Verification: tests con fixtures: `.exe` firmado con el certificado de prueba y publisher esperado → `Verified`; un byte cambiado → `Untrusted`; publisher distinto → `Untrusted`; doble de `WinVerifyTrust` con `CRYPT_E_REVOCATION_OFFLINE` y publisher esperado → `UnknownVersion` con motivo «revocación no comprobable» (manual: se pregunta mostrando el motivo; desatendido: saltada); `.exe` sin firma con hash de la tabla → `Verified`; hash de otra versión conocida → `Untrusted`; `node.exe` alcanzado por un junction del `PATH` (fixture de nvm4w) → se verifica y se lanza la ruta final; paquete npm simulado con `npm-cli.js` modificado, con un `lib\*.js` modificado, con un `.js` añadido, con un fichero borrado o con un junction dentro → `Untrusted`; versión fuera de la tabla → `UnknownVersion` (manual: confirmación con ruta y hash; desatendido: saltada); fixture de corepack: shim + paquete real en la caché con su lista en la tabla → `Verified` y se lanza `node.exe <caché>\…\bin\pnpm.cjs`, caché vacía → `UnknownVersion`, paquete de la caché con un fichero cambiado → `Untrusted`, `lastKnownGood.json` de 2 MB o mal formado → `UnknownVersion` con motivo; `site-packages\pip\` simulado con un fichero añadido → `Untrusted` y con un `__pycache__` → se ignora; el registro trae estado, motivo y hash; (ronda 3) fixtures de ACL (escritura del usuario en la carpeta de la herramienta, en `Lib\` o en `sdk\` → `UnknownVersion` con motivo; solo lectura → sigue); `.corepack` de 1 KiB → verificado, de 5 KiB u otro fichero extra → `Untrusted`; con el proceso falso vivo, escribir o borrar un fichero del paquete falla por compartición; un `.npmrc`, `package.json` con `packageManager`, `pnpm-workspace.yaml`, `.yarnrc` o `.yarnrc.yml` en una carpeta antecesora simulada → `UnknownVersion` con motivo y el `.npmrc` del `%USERPROFILE%` simulado no bloquea; un `json.py` falso en el `site-packages` simulado no se carga (`sys.path.append`); prueba en CI contra el `npm` del zip oficial de Node de `versions.json` (sin falsos «no confiable»).
  - Nota (2026-12-02, decisión del usuario, primera CI): el `npm` del zip oficial de Node difiere del tarball del registro (CRLF, espacios finales, `test/` podados, `.npmrc` vacío), así que la tabla guarda también la variante `npm-node` (herramienta aparte, misma versión; `scripts/known-tools/`, fuente `node-zip` con SHA-256 fijado y comprobado contra `SHASUMS256.txt`, solo `node_modules/npm/` de la última release con 7 días o más de las líneas 22, 24 y 26). `verify/package.rs` acepta un `npm` solo si coincide entero y sin normalizar con la variante del registro o con la de Node; mezclar ficheros de las dos o cambiar un `.js` → `Untrusted`. Tests: `crates/cleaner/tests/verify.rs` (tres casos) y `crates/cleaner/tests/node_zip_npm.rs` contra el zip real.
  - Depends on: T16, T41
  - Agent: Opus `medium` (seguridad y FFI de confianza de Windows).

- [x] T17 — Plan de limpieza guardado con id, dry-run, cancelación, vaciado de la Papelera aparte, registro de operaciones y mutex de limpieza (REQ-026, REQ-027, REQ-029, REQ-034, REQ-060, REQ-078)
  - Files or modules: `crates/cleaner/src/plan.rs` (`CleanupPlan` con id, construido desde la vista previa y guardado en el motor con la ruta, el tamaño, la identidad `(VolumeSerial, FileId)` y la regla de cada candidato, y para los comandos la ruta absoluta, la línea exacta, el estado de verificación y el SHA-256 (si el hash cambia al ejecutar, el comando no se lanza); `confirm(plan_id, candidate_ids, permanent_ids)` es la única entrada; nada se ejecuta sin ella), `crates/cleaner/src/env.rs` (entorno y raíz inyectados: el motor nunca lee el entorno real por su cuenta), `crates/cleaner/src/dry_run.rs`, `crates/cleaner/src/oplog.rs` (JSON Lines en `%LOCALAPPDATA%\Spacewise\operations\` con la ruta original de cada elemento para restaurarlo desde la Papelera de Windows; rotación a 10 MB y 5 ficheros; ruta inyectable en tests), `crates/cleaner/src/recycle_bin.rs` (trait `RecycleBin` con `SHQueryRecycleBinW`/`SHEmptyRecycleBinW` como operación aparte; doble en los tests, nunca la Papelera real), `crates/cleaner/src/lock.rs` (REQ-078: mutex con nombre `Local\Spacewise-<SID>-cleanup` con `CreateMutexW`; `try_acquire` sin espera para la tarea programada y para la app; `WAIT_ABANDONED` → se toma y se registra; `confirm`, la escritura de `history.json` y la rotación del registro solo corren con el guardián tomado; el nombre en tests lleva un sufijo aleatorio).
  - Verification: tests de REQ-026 (plan creado y descartado sin confirmar → hash de rutas y tamaños idéntico; id de candidato ajeno al plan → `Rejected`), REQ-027 (dry-run con 3 reglas: árbol idéntico, ejecutable falso sin llamadas, mismo informe que la real), REQ-034 (una línea JSON válida por elemento con hora, regla, ruta, tamaño, acción y resultado), REQ-029 (resultado distingue `MovedToRecycleBin` de `Freed`; vaciar llama al doble), REQ-060 (rotación), cancelación a mitad: termina el elemento en curso y el registro refleja lo hecho; REQ-078 (con el mutex retenido por otro proceso de prueba, `confirm` devuelve `Busy` sin tocar el árbol ni el registro; mutex abandonado → se toma y se registra; dos escritores que se turnan con el mutex dejan todas las líneas válidas y como mucho 5 ficheros).
  - Depends on: T15, T16, T40
  - Agent: Sonnet `medium`.

- [x] T18 — `spacewise-cli` headless: `scan`, `plan` y `clean` sobre el mismo motor, sin ventana de consola, modo desatendido seguro, exclusión con la limpieza manual, resultado y notificación (REQ-066, REQ-067, REQ-068, REQ-069, REQ-078)
  - Files or modules: `crates/cli/src/main.rs` (que T9 le cede: `#![windows_subsystem = "windows"]` para que la tarea programada no abra consola, y `AttachConsole(ATTACH_PARENT_PROCESS)` al arrancar para que `bench` y `tasks` impriman cuando los lanza una persona desde una terminal), `crates/cli/src/{scan,plan,clean,scheduled}.rs` (sin `tauri` ni WebView; `clean` solo acepta un `plan_id` guardado o `--task <id>`, nunca rutas; `SetDefaultDllDirectories` al arrancar como la app; toda ejecución salvo `wait-idle` toma durante su vida el mutex `Local\Spacewise-<SID>-cli-running` (REQ-072); `wait-idle --timeout <s> [--kill-on-timeout]` (REQ-072: sondea `cli-running` sin tomarlo y, al vencer el plazo, termina solo los procesos cuya imagen es la ruta exacta de su propio `spacewise-cli.exe`; códigos 0 libre, 3 terminado, 4 no liberado); `--task` toma el mutex de T17 sin esperar y, si está ocupado, registra «saltada: otra limpieza en curso», guarda el resultado y avisa), `crates/cleaner/src/unattended.rs` (política desatendida: modo por defecto «solo escanear y avisar»; en «limpiar» solo reglas `seguro` elegidas: `delete`/`recycle` siempre `Recycle`, `PermanentDelete` → `Rejected`, y `command` solo con herramienta `Verified` en esa ejecución; freno relativo por regla: mediana de las últimas N ejecuciones (N = 5) en `scheduled\history.json`, se salta la regla que va a mover más de 3x la mediana y más de 1 GB, las demás siguen; primera ejecución contra la vista previa guardada al crear la tarea; factor, mínimo y N configurables y freno desactivable), `crates/cleaner/src/scheduled_store.rs` (definiciones de tareas en `%LOCALAPPDATA%\Spacewise\scheduled\tasks.json` validadas con límites según REQ-062, y resultados por ejecución en `scheduled\results\` rotados), `crates/cli/src/notify.rs` (trait `Notifier`; implementación con toast de WinRT y el AppUserModelID del instalador; doble en tests).
  - Verification: tests del CLI con la guarda de sandbox de `testkit` y el entorno inyectado: `scan`/`plan`/`clean` sobre un árbol temporal (resultado y una línea de registro por elemento); `clean C:\algo` → error de uso sin tocar nada; tarea sin modo → solo escanea y avisa; regla `revisar` en la definición → rechazada; borrado definitivo → `Rejected`; con medianas de 200 MB, una regla que va a mover 1,5 GB se salta con aviso y otra normal se limpia; caché con mediana 10 MB que va a mover 200 MB → se limpia (bajo el mínimo de 1 GB); primera ejecución contra la vista previa; freno desactivado → nada se salta por tamaño; regla `command` con herramienta `UnknownVersion` → saltada con aviso y con `Verified` (doble) → ejecutada; ruta protegida → saltada; fichero de resultado escrito y el `Notifier` doble recibe el resumen; `wait-idle` con un doble que retiene `cli-running`: libre antes del plazo → 0, plazo vencido con `--kill-on-timeout` → lo termina y 3, otro proceso con distinta ruta de imagen nunca se termina, y un CLI normal retiene `cli-running` y lo suelta al salir; con el mutex retenido por un doble → la tarea se salta con el motivo y no toca el árbol ni `history.json` (REQ-078); `dumpbin /headers spacewise-cli.exe` muestra el subsistema `Windows GUI` y `spacewise-cli bench <ruta>` lanzado desde una terminal sigue imprimiendo su JSON; review: `cargo tree -p spacewise-cli` sin `tauri`.
  - Depends on: T9, T17, T40
  - Agent: Sonnet `medium` (plan claro sobre el motor ya hecho; la política desatendida la revisa T19).

- [x] T19 — Checkpoint de seguridad del motor de limpieza, del aislamiento de procesos y del modo desatendido (REQ-030, REQ-031, REQ-050, REQ-061, REQ-068, REQ-077)
  - Files or modules: solo lectura de `crates/cleaner`, `crates/rules`, `crates/cli` y los módulos `ffi`; los hallazgos vuelven a T14–T18.
  - Verification: `personal-security-reviewer` sin hallazgos bloqueantes abiertos sobre el camino destructivo (revalidación, decisión, Papelera, borrado definitivo, comandos, plan), el entorno y la carpeta de trabajo del proceso hijo (REQ-077), la verificación de paquetes y corepack (T40), el mutex (REQ-078), los bloques `unsafe` y la política desatendida del CLI; no empieza T20 con un hallazgo bloqueante abierto.
  - Depends on: T18
  - Agent: `personal-security-reviewer` (Opus `medium`, seguridad).

### Fase 4 — Backend de la app (`src-tauri`)

- [x] T20 — Puente IPC y estado: contrato, validación de argumentos, capabilities mínimas, CSP, WebView2 y DLL (REQ-005, REQ-026, REQ-034, REQ-048, REQ-050, REQ-056, REQ-057, REQ-059, REQ-061, REQ-076, REQ-078)
  - Files or modules: `src-tauri/src/ipc/` (comandos `list_drives`, `start_scan`, `cancel_scan`, `get_node`, `get_recommendations`, `build_preview` → devuelve `plan_id`, `dry_run(plan_id)`, `run_cleanup(plan_id, candidate_ids, permanent_ids)` **sin ningún campo de ruta ni flag de regla** (con el mutex de REQ-078 ocupado devuelve `Busy`), `confirm_unknown_tool(plan_id, tool_id)` (abre el diálogo nativo `TaskDialogIndirect` de REQ-076 desde Rust; solo esos dos ids; el backend toma ruta y hash del plan guardado y guarda la aprobación con `verify::approvals`), `empty_recycle_bin`, `get_oplog`, `export_oplog()` **sin argumentos**: abre desde Rust el diálogo nativo «Guardar como» (`IFileSaveDialog` del crate `windows`, detrás del trait `SaveDialog`) y escribe donde elige el usuario; ninguna ruta viaja por el IPC; `get_cleanup_busy` para que la UI sepa si hay otra limpieza en curso; eventos `scan://progress`; cada argumento validado en Rust: longitud de cadenas, tamaño de listas, ids existentes, enums; panics capturados con `catch_unwind` en la frontera y devueltos como error), `src-tauri/src/state.rs` (planes guardados por id), `src-tauri/src/main.rs` (`SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR)` y `SetDllDirectoryW("")` como primera instrucción), `src-tauri/capabilities/main.json` (solo los comandos propios, solo la ventana principal; sin plugins `fs`, `shell`, `http` ni `opener`), `src-tauri/tauri.conf.json` (CSP sin `unsafe-eval` ni `unsafe-inline` en `script-src`, `connect-src ipc: http://ipc.localhost` y nada más, porque el updater descarga desde Rust, `devtools` apagadas en release, navegación y `window.open` bloqueados con `on_navigation`/`on_new_window`, `additionalBrowserArgs` que cortan las conexiones propias de WebView2, `isolation` según la decisión de T4), `src/ipc/types.ts`, `src/ipc/client.ts`, `src/ipc/mock.ts` (cliente simulado para tests y para desarrollar la UI sin backend). Los tests de `src-tauri` usan el entorno inyectado y la guarda de sandbox de `testkit`.
  - Verification: tests de Rust de los comandos con crates reales sobre un árbol temporal; REQ-026/REQ-050 (`run_cleanup` con un id ajeno al plan → `Rejected`; `src-tauri/src/native_confirm.rs` (trait con `TaskDialogIndirect`, «Cancelar» por defecto, con doble en los tests): `run_cleanup` con `permanent_ids` y el doble en «Cancelar» o sin la casilla → nada se borra de forma definitiva; `confirm_unknown_tool` con el doble en «Cancelar» → la decisión no se guarda (REQ-050, REQ-076); `permanent_ids` con un candidato de regla `revisar` → `Rejected`; árbol intacto); REQ-057 (cadena de 1 MB, lista de 10⁶ ids, enum desconocido → error tipado); REQ-061 (comando que provoca un panic → error y la app sigue); REQ-076 (`confirm_unknown_tool` con un `plan_id` o un `tool_id` ajenos → `Rejected`; con ids válidos guarda la aprobación con el hash del plan); REQ-034 (`export_oplog` con el doble de `SaveDialog`: escribe en la ruta del doble y cancelar no escribe nada); REQ-078 (`run_cleanup` con el mutex retenido por un doble → `Busy`, árbol intacto); review de que ningún tipo de comando IPC tiene campos de ruta ni de hash; test de contrato que compara el JSON serializado por Rust con fixtures que consumen los tests de TS; review de capabilities, CSP (`connect-src` sin GitHub), `devtools`, navegación y `additionalBrowserArgs`; test de arranque que comprueba la política de búsqueda de DLL.
  - Depends on: T4, T8, T13, T19
  - Agent: Sonnet `medium`.

- [x] T21 — Ajustes, datos locales con ACL del usuario, log rotado e instancia única segura (REQ-036, REQ-049, REQ-060, REQ-062, REQ-064)
  - Files or modules: `src-tauri/src/settings.rs` (tamaño máximo 256 KB antes de parsear; marcadores validados con `rules::resolve`; inválido → valores por defecto con motivo), `src-tauri/src/data_dir.rs` (`%LOCALAPPDATA%\Spacewise\` con la ACL heredada del perfil; «Borrar datos locales»), `src-tauri/src/logging.rs` (rotación a 10 MB, 5 ficheros, en `logs\`; sin tokens ni identificadores del equipo), `src-tauri/src/single_instance.rs` (la segunda instancia solo enfoca la ventana; sus argumentos se descartan), comandos IPC `get_settings`, `set_settings`, `delete_local_data`.
  - Verification: test de la ruta de datos y de «Borrar datos locales» (REQ-049); ajustes de 10 MB, JSON mal formado y marcador inválido → rechazados con motivo y la app arranca con valores por defecto (REQ-062); rotación del log (REQ-060); carpeta de datos sin ACE explícitas para otros usuarios; segunda instancia con `C:\`, `--clean` y `spacewise://run` → solo enfoca la ventana (REQ-064); review del manifiesto `asInvoker`.
  - Depends on: T20
  - Agent: Sonnet `medium`.

- [x] T22 — Integración con el Programador de tareas de Windows en un crate sin Tauri: tareas del usuario que lanzan `spacewise-cli`, definición completa, `tasks remove-all` para el desinstalador, sin proceso residente (REQ-067, REQ-070, REQ-072)
  - Files or modules: `crates/scheduler/` (crate sin `tauri`; trait `TaskScheduler`; implementación con la API COM `ITaskService`: carpeta `\Spacewise\`, `TASK_LOGON_INTERACTIVE_TOKEN`, `TASK_RUNLEVEL_LUA`, `StartWhenAvailable`, `MultipleInstancesPolicy = TASK_INSTANCES_IGNORE_NEW`, `ExecutionTimeLimit = PT2H`, `DisallowStartIfOnBatteries` y `StopIfGoingOnBatteries` activados, `Hidden`, acción con la ruta absoluta de `spacewise-cli.exe` instalado y `--task <id>` como único argumento; nunca `schtasks.exe`; revalidación y corrección de la ruta del CLI; `remove_all()` borra solo las tareas de `\Spacewise\` y la carpeta; único `unsafe` en su `ffi`), `crates/cli/src/tasks.rs` (subcomando `spacewise-cli tasks remove-all` sobre `crates/scheduler`; T18 le cede el registro del subcomando en `main.rs`), `src-tauri/src/scheduled_ipc.rs` (comandos IPC `list_scheduled`, `create_scheduled`, `update_scheduled`, `delete_scheduled`, `get_scheduled_result`, argumentos validados como REQ-057, sobre `crates/scheduler`; corrección de la ruta del CLI al arrancar y tras actualizar).
  - Verification: tests con el doble de `TaskScheduler` (definición esperada con `MultipleInstancesPolicy`, `ExecutionTimeLimit`, batería y `Hidden`; ruta antigua del CLI corregida al arrancar; tarea fuera de `\Spacewise\` intacta); `spacewise-cli tasks remove-all` con el doble → borra solo `\Spacewise\` y la carpeta; `cargo tree -p spacewise-scheduler` sin `tauri`; test de integración marcado `#[ignore]` por defecto y corrido con `pesado.sh` que registra una tarea real en `\Spacewise-test-<uuid>\` con la cuenta estándar, lee su definición (`LogonType`, `RunLevel`, acción) y la borra al terminar, también si falla; review: sin `schtasks.exe`, sin escrituras en `...\CurrentVersion\Run`, sin servicio.
  - Depends on: T18, T21
  - Agent: Sonnet `medium` (COM con definición ya decidida).

- [x] T23 — Checkpoint de seguridad del motor, del IPC y de la programación (REQ-055, REQ-056, REQ-057, REQ-059, REQ-061, REQ-064, REQ-067, REQ-070)
  - Files or modules: solo lectura de `src-tauri/`, `crates/scheduler/`, `src/ipc/` y del modelo de amenazas; los hallazgos vuelven a T20–T22.
  - Verification: `personal-security-reviewer` contra `docs/security/threat-model.md` sin hallazgos bloqueantes abiertos (IPC, capabilities, CSP, ajustes, instancia única, DLL, tareas programadas y ruta del CLI); el modelo de amenazas se actualiza con lo aprendido; la UI (T28) no empieza con un hallazgo bloqueante abierto.
  - Depends on: T20, T21, T22
  - Agent: `personal-security-reviewer` (Opus `medium`, seguridad).

- [x] T24 — Actualizaciones desde GitHub Releases: clave del updater, firma, sin downgrade, solo HTTPS, pregunta antes de instalar e interruptor en Ajustes (REQ-046, REQ-048, REQ-052, REQ-058)
  - Files or modules: `scripts/updater/` (generación de la clave con `tauri signer generate`; privada cifrada con DPAPI en `~\.claude\secrets\_shared\` y como secreto cifrado del repo para CI; pública en `tauri.conf.json`), `src-tauri/src/updater.rs` (`tauri-plugin-updater`, endpoint `https://github.com/<owner>/spacewise/releases/latest/download/latest.json`, sin cabeceras ni identificadores del equipo; rechaza versiones iguales o anteriores y URL que no sean `https://` de GitHub), integración con `settings.rs` (campo `updates_enabled`, por defecto `true`).
  - Verification: test con un servidor local simulado (pregunta antes de instalar; rechazo → nada descargado; apagado → cero peticiones; fallo de red → sin error bloqueante; versión anterior → no se ofrece; URL `http://` u otro dominio → rechazada); manual: actualización servida en local con un byte cambiado → rechazada (REQ-046); Gitleaks sin la clave privada.
  - Depends on: T21
  - Agent: Sonnet `medium`.

### Fase 5 — Diseño (antes de cualquier tarea de UI)

- [x] T25 — Dirección visual con la skill `anthropic-skills:impeccable`: contrato de dirección, tipografía, paleta, movimiento y maquetas de las pantallas clave; aprobación del usuario (REQ-014, REQ-016, REQ-017, REQ-054) — **maqueta lista, pendiente de aprobación** (`design/direction.md`, `design/mockups/`, `design/screens/`; 2026-12-02)
  - Files or modules: `design/direction.md` (contrato de dirección: principios, qué evitar —degradados morados, rejillas de tarjetas con sombra, emojis como iconos, Inter por defecto, glassmorphism cliché—, tipografía con licencia libre autoalojada, paleta base, movimiento y su versión con «reducir animaciones»), `design/mockups/` (resumen del disco con la barra por categorías, recomendaciones y el progreso del escaneo con «Cancelar»; explorador sunburst/treemap; vista previa y confirmación de limpieza incluida la doble confirmación de REQ-050 y las reglas de guía con «Copiar»; claro y oscuro), `design/APPROVED` (marca de aprobación: una línea con la fecha y quién aprueba; la escribe la sesión principal cuando el usuario aprueba).
  - Verification: maquetas en claro y oscuro de las tres pantallas; **puerta: el usuario aprueba la dirección visual** y existe `design/APPROVED` con fecha; T26–T28 comprueban la marca al empezar y se paran si falta.
  - Depends on: none (puede empezar en paralelo con la fase 0)
  - Agent: Opus `medium` (diseño).

- [x] T26 — Paleta y especificación de gráficos con la skill `dataviz`: categorías, barra, sunburst/treemap, accesible en claro y oscuro (REQ-014, REQ-017, REQ-054)
  - Files or modules: `design/dataviz.md` (paleta categórica de las 10 categorías validada con el validador de la skill, colores de estado, especificación de marcas, etiquetas, leyenda, foco y tooltip), `design/palette.json`.
  - Verification: `design/APPROVED` existe; el validador de la skill pasa en claro y oscuro (contraste y distinción entre categorías); coherente con el contrato de T25.
  - Depends on: T25
  - Agent: Sonnet `medium`.

- [x] T27 — `DESIGN.md` y tokens con `impeccable-documenter` (REQ-054)
  - Files or modules: `design/DESIGN.md` y su sidecar, `src/styles/tokens.css` (variables CSS de color, tipografía, espaciado, radios, movimiento, para claro y oscuro), `src/assets/fonts/` (fuentes autoalojadas con su licencia).
  - Verification: `design/APPROVED` existe; tokens que cubren todo lo que piden las maquetas; ningún color ni tamaño literal fuera de `tokens.css` (regla de lint de T28).
  - Depends on: T25, T26
  - Agent: `impeccable-documenter` (definido por el usuario para esto); modelo Sonnet `medium`.

### Fase 6 — UI (`src/`), después de la aprobación de T25, la puerta de T9 y el checkpoint T23

- [x] T28 — Base de la UI: shell, estado, i18n es/en, tema de Windows, teclado, «reducir animaciones» y texto no confiable siempre escapado (REQ-017, REQ-037, REQ-038, REQ-056)
  - Files or modules: `src/app/` (layout, navegación, estado global), `src/i18n/` (`es.json`, `en.json`, detección `es-*` → español, cambio sin reiniciar, `Intl.NumberFormat`/`DateTimeFormat`, unidades en base 1024), `src/lib/untrusted-text.ts` (muestra nombres y rutas como texto: neutraliza caracteres de control y bidi con su marca visible; se usa en lista, explorador, tooltip, SVG `<title>`, `aria-label` y vista previa), `src/styles/global.css`, reglas de ESLint en `eslint.config.js` (cadenas literales en JSX, colores literales, `react/no-danger` y prohibición de `innerHTML`/`outerHTML`/`insertAdjacentHTML`).
  - Verification: `design/APPROVED` existe; test de cambio de idioma; test de recomendación en `es` y `en` (`1,5 GB` frente a `1.5 GB`); `scripts/check-i18n-keys.mjs` en verde; test de `prefers-reduced-motion` y `prefers-color-scheme`; test de `untrusted-text` con `<img src=x onerror=alert(1)>`, `{{7*7}}`, `${x}`, U+202E y `\u0007`.
  - Depends on: T9, T20, T23, T27
  - Agent: Sonnet `medium`.

- [x] T29 — Lista de discos y resumen: progreso del escaneo con cancelación, barra por categorías, leyenda y recomendaciones (REQ-001, REQ-005, REQ-011, REQ-014, REQ-015, REQ-018)
  - Files or modules: `src/features/drives/` (lista de unidades, progreso del escaneo con tamaño acumulado, nodos mayores y botón «Cancelar» que llama a `cancel_scan`, barra segmentada, leyenda, recomendaciones con nombre, tamaño, riesgo, si se regenera y qué se pierde; candado en zonas protegidas), tests de componente.
  - Verification: test de componente: el progreso se actualiza con eventos simulados y «Cancelar» llama a `cancel_scan`; un segmento y una entrada de leyenda por categoría no vacía; 5 recomendaciones simuladas en orden y con sus campos; nodo `protected: true` sin acciones y con candado.
  - Depends on: T28
  - Agent: Sonnet `medium`.

- [x] T30 — Explorador sunburst/treemap navegable con migas y teclado (REQ-012, REQ-013, REQ-016, REQ-018)
  - Files or modules: `src/features/explorer/` (layout con `d3-hierarchy`, render SVG propio, migas de pan, `Backspace`, foco y tooltip con nombre, tamaño y % del padre usando `untrusted-text`, «otros» no expandible, candado), tests.
  - Verification: test de componente: «otros» no se expande, nodo protegido sin acciones; la medida de 200 ms de REQ-042 se hace en Playwright en T34.
  - Depends on: T28
  - Agent: Sonnet `medium`.

- [x] T31 — Vista previa, dry-run, confirmación, doble confirmación del borrado definitivo, reglas de guía y acción oficial, resultados y registro (REQ-001, REQ-022, REQ-023, REQ-024, REQ-026, REQ-027, REQ-029, REQ-034, REQ-050, REQ-076, REQ-078)
  - Files or modules: `src/features/cleanup/` (vista previa con ruta, tamaño y acción; preselección solo `seguro`; en una unidad extraíble o USB, recomendaciones solo informativas, sin botón de limpiar; reglas `command` con la ruta absoluta del ejecutable y del JS, la línea exacta y su estado de verificación; «versión desconocida» pide confirmación mostrando ruta, SHA-256 y motivo (también «revocación no comprobable») y la confirma con `confirm_unknown_tool(plan_id, tool_id)`; con otra limpieza en curso (`get_cleanup_busy` o `Busy`), el botón de confirmar queda desactivado con el aviso; exportar el registro llama a `export_oplog()` sin ruta; «no confiable» sin opción de ejecutar; reglas `guide_only` con su texto `command` y botón «Copiar»; reglas informativas con la acción oficial como texto para copiar o enlace `ms-settings:` que abre el backend con un comando propio de lista cerrada, nunca una URL que venga del seed; dry-run; diálogo de borrado definitivo en dos pasos solo en candidatos que lo admiten; resumen «movido a la Papelera» frente a «liberado»; vaciar la Papelera con su propia confirmación; visor y exportación del registro con la ruta original para restaurar desde la Papelera), tests.
  - Verification: tests de componente de REQ-022 (guía con «Copiar» y sin botón de ejecutar), REQ-023, REQ-029, REQ-050 (la opción no aparece en `revisar`; el primer diálogo de la app muestra lista y tamaño y la segunda confirmación la hace el diálogo nativo del backend, así que la UI solo espera su resultado); cerrar la vista previa sin confirmar no llama a `run_cleanup`; `run_cleanup` recibe solo `plan_id` e ids; confirmar una «versión desconocida» llama a `confirm_unknown_tool` solo con `plan_id` y `tool_id` y muestra el motivo; candidatos de una unidad extraíble sin botón de limpiar (REQ-001); con el mutex ocupado (cliente simulado) el botón de confirmar está desactivado con el aviso (REQ-078); exportar llama a `export_oplog()` sin argumentos.
  - Depends on: T28
  - Agent: Sonnet `medium`.

- [x] T32 — Ajustes: idioma, tamaño en disco o lógico, rutas de marcadores, actualizaciones y borrar datos locales; diálogo de actualización (REQ-007, REQ-020, REQ-049, REQ-052)
  - Files or modules: `src/features/settings/`, `src/features/update/` (diálogo «hay una versión nueva, ¿instalar?»), tests.
  - Verification: test de componente: cambiar a tamaño lógico cambia los totales; editar `{SteamLibrary}` llama a `set_settings` y un valor rechazado muestra su motivo; apagar actualizaciones persiste; «Borrar datos locales» pide confirmación.
  - Depends on: T28, T24
  - Agent: Sonnet `medium`.

- [x] T33 — Ajustes de programación y resultado de la última ejecución (REQ-068, REQ-069, REQ-071)
  - Files or modules: `src/features/scheduled/` (lista de tareas con su próxima y última ejecución; crear y editar: frecuencia y hora, modo «solo escanear y avisar» por defecto o «limpiar», reglas `seguro` elegibles (las `command` con su estado de verificación), freno relativo (3x y 1 GB por defecto, N = 5, desactivable); borrar con confirmación; aviso al abrir la app con el resultado de la última ejecución), tests.
  - Verification: test de componente con el cliente simulado: crear con valores por defecto deja «solo escanear y avisar»; la lista de reglas solo ofrece `seguro`; el freno viene activado con 3x y 1 GB y se puede cambiar o desactivar; borrar pide confirmación y llama a `delete_scheduled`; al abrir con un resultado pendiente se muestra el resumen.
  - Depends on: T22, T28
  - Agent: Sonnet `medium`.

- [x] T34 — Pruebas end-to-end, rendimiento en navegador real, nombres maliciosos y auditoría de accesibilidad (REQ-016, REQ-017, REQ-026, REQ-042, REQ-056)
  - Files or modules: `e2e/` (Playwright contra la UI servida por Vite con el cliente simulado de `src/ipc/mock.ts`), `playwright.config.ts`.
  - Verification: entrar tres niveles en el explorador y volver por migas y por `Backspace`; abrir y cerrar la vista previa sin confirmar no ejecuta nada; con 40 hijos y 4 niveles, del clic al dibujo < 200 ms con `performance.mark` (REQ-042); un árbol simulado con nombres maliciosos (HTML, plantillas, bidi, control) se muestra literal en lista, explorador, tooltip y vista previa y no ejecuta nada (REQ-056); `@axe-core/playwright` sin violaciones de contraste en las vistas principales, en claro y oscuro; recorrido solo con teclado.
  - Depends on: T29, T30, T31, T32, T33
  - Agent: Sonnet `medium`.

### Fase 7 — Empaquetado, firma y documentación

- [x] T35 — Instalador NSIS por usuario, firma de prueba solo en local, `signCommand` preparado para Azure, binario endurecido, CLI instalado, actualización que respeta las tareas y release reproducible en GitHub (REQ-036, REQ-044, REQ-045, REQ-046, REQ-053, REQ-059, REQ-063, REQ-069, REQ-070, REQ-072, REQ-075)
  - Files or modules: `.cargo/config.toml` (de T1: añade `/DEPENDENTLOADFLAG:0x800` y `/DELAYLOAD` para las DLL importadas que no son KnownDLLs, REQ-059), `src-tauri/tauri.conf.json` (sección `bundle`: `nsis.installMode: currentUser`, WebView2 por usuario, `signCommand` leído de variables de entorno), `src-tauri/nsis/hooks.nsh` (rechazo de Windows anterior a 19045 o de 32 bits; instala `spacewise-cli.exe` junto a `Spacewise.exe`; acceso directo del menú Inicio con el AppUserModelID que usan los toasts; `NSIS_HOOK_PREINSTALL`: antes de copiar, ejecuta con `ExecWait` (instrucción incorporada de NSIS, sin plugins de terceros) el `spacewise-cli.exe` ya instalado con `wait-idle --timeout 60 --kill-on-timeout` (T18: sondea `Local\Spacewise-<SID>-cli-running` y, si sigue ocupado, el propio binario firmado termina los procesos con esa ruta de imagen), anota el código de salida en el log del instalador y, si es 4, aborta con un mensaje; si no hay CLI instalado (primera instalación) el paso se omite; `NSIS_HOOK_PREUNINSTALL`: ejecuta antes el mismo `wait-idle` (REQ-072) y, si **no** es modo actualización (`$UpdateMode` de Tauri), ejecuta `spacewise-cli.exe tasks remove-all` (T22); en modo actualización no borra las tareas; sin entrada en `Run` ni en Inicio), `scripts/installer/test-update-hook.ps1` (prueba del gancho: instala en una carpeta de prueba, registra una tarea en una carpeta de prueba del Programador, ejecuta el instalador nuevo con `/S /UPDATE` y comprueba que la tarea sigue; luego desinstala y comprueba que ya no está), `scripts/signing/new-test-cert.ps1` (certificado de prueba en el almacén del usuario, nunca en el repo ni en CI), `scripts/signing/sign.ps1` (signtool con marca de tiempo; modo Azure Artifact Signing por variables), `.github/workflows/release.yml` (Actions fijadas por SHA; `permissions: contents: read` salvo el job que publica, con `contents: write`; ejecuta antes `scripts/known-tools/update.mjs --check` (T41), que regenera la tabla desde `versions.json` del commit y falla si no es idéntica a la versionada (la release nunca amplía la lista); nunca usa el certificado de prueba: sin la firma de producción de Azure configurada, publica los artefactos sin firma Authenticode (solo con la firma del updater) y las notas de la release lo dicen; build reproducible; sube instalador, `.sig`, `latest.json`, `SHA256SUMS` y `sbom.cdx.json` (CycloneDX de Cargo y npm) a GitHub Releases; secretos como secretos del repo, nunca en ficheros).
  - Verification: `signtool verify /pa /v` sobre el instalador, `Spacewise.exe` y `spacewise-cli.exe` en la máquina de desarrollo; `mt.exe -inputresource:Spacewise.exe;#1` muestra `asInvoker`; `dumpbin /headers` muestra `Guard`, `Dynamic base`, `High Entropy VA` y `DependentLoadFlag 800` en `Spacewise.exe` y `spacewise-cli.exe`; con un `version.dll` canario junto a los `.exe` copiados a una carpeta temporal, no se carga; instalación sin UAC con cuenta estándar y `icacls` de la carpeta sin escritura para otros usuarios; `scripts/check-workflows.mjs` en verde; review del hook de versión/arquitectura; `scripts/installer/test-update-hook.ps1` con `pesado.sh`: en modo actualización la tarea de prueba sigue y tras desinstalar ya no está; con un `spacewise-cli` de prueba que retiene `cli-running`, el instalador espera y, pasados 60 s, lo termina por ruta de imagen y lo anota, y con uno que no se puede terminar aborta (código 4); el desinstalador espera igual antes de `tasks remove-all`; review de `release.yml`: sin certificado de prueba y con la nota «sin firma Authenticode de producción» mientras no haya Azure; REQ-045 queda preparado y marcado como no verificado hasta la decisión de pago.
  - Depends on: T18, T22, T24, T41
  - Agent: Sonnet `medium`.

- [x] T42 — Versión portable «sin tareas»: carpeta de datos compartida por app y CLI con el fichero `portable` y DACL propia, detección del lado seguro, programación desactivada, actualizaciones solo como aviso con enlace y zip firmado en la release (REQ-049, REQ-059, REQ-060, REQ-079)
  - Files or modules: `crates/cleaner/src/data_dir.rs` (nuevo; excepción anotada a la regla de T1 de declarar los `mod` de antemano: T1 ya cerró y nadie más toca `crates/cleaner/src/lib.rs` en la Fase 7, así que T42 añade solo esa línea): `DataDirMode::{Installed, Portable}` y `resolve(exe_dir, env)` con raíz y entorno inyectados: `portable` debe ser fichero regular (sin reparse point) junto al `.exe`; `data\` se crea si falta y, al crearlo y en cada arranque, recibe una DACL protegida (sin herencia; control total solo para el usuario actual y SYSTEM); se comprueba con `FILE_FLAG_OPEN_REPARSE_POINT` que no es reparse point, que el dueño es el usuario actual, que ninguna ACE da escritura a otro SID, que el volumen tiene `FILE_PERSISTENT_ACLS` y que admite escritura escribiendo un fichero temporal; si algo falla, error tipado `DataDirUnavailable { reason }`, nunca vuelta a `%LOCALAPPDATA%`; `is_installed(exe_path)` lee `InstallLocation` de la clave de desinstalación de `HKCU` (solo lectura), quita comillas y barra final, normaliza las dos rutas con `GetFinalPathNameByHandleW` y compara la carpeta del `.exe` por igualdad exacta sin distinguir mayúsculas; clave ausente, ilegible o distinta → portable. `src-tauri/src/data_dir.rs` (de T21) pasa a delegar en esa función y fija la carpeta de datos de WebView2 (`data\EBWebView` en portable) antes de crear la ventana, de modo que Tauri no cree `%LOCALAPPDATA%\<identifier>\` ni `%APPDATA%\<identifier>\`; «Borrar datos locales» borra la carpeta del modo activo con el borrado sin seguir reparse points del cleaner y, en portable con datos en `%LOCALAPPDATA%`, deja `scheduled\` intacto y lo dice en el diálogo; `src-tauri/src/settings.rs` (de T21): ajustes con versión de formato mayor → solo lectura, no se reescriben. `src-tauri/src/webview_check.rs` (detecta WebView2 con `GetAvailableCoreWebView2BrowserVersionString`, detrás de un trait para poder simularlo, antes de crear la ventana; si falta, `MessageBoxW` con el texto en el idioma del sistema). `src-tauri/src/main.rs` y `crates/cli/src/main.rs` (de T20 y T18, rutina de `SetDefaultDllDirectories`): en portable no se añade la carpeta del `.exe` a la búsqueda de DLL. `crates/cli/src/main.rs` y `crates/cli/src/scheduled.rs` (resuelven la carpeta con la misma función; en portable, `tasks` y `--task` → error de uso sin llamar a `crates/scheduler`, y no se toma `cli-running`: solo lo toma el CLI cuya ruta es la instalada). Comandos IPC de programación de T22 → `UnsupportedInPortable` en portable; la corrección de ruta de REQ-070 solo apunta a `InstallLocation\spacewise-cli.exe`; nuevo campo `portable: bool` en `get_settings`. `src-tauri/src/updater.rs` (de T24): en portable, tras validar `latest.json` con las reglas de REQ-058, solo emite el aviso con la versión; el botón llama a un comando IPC `open_releases_page` sin argumentos que abre con `ShellExecuteW` la constante `RELEASES_URL` compilada (`https://github.com/<owner>/spacewise/releases/latest`), sin plugin `opener`. `src/features/settings/` y `src/features/schedule/` (de T32 y T33): la sección de programación no se muestra en portable; el diálogo de actualización muestra el aviso con el botón «Abrir la página de descargas»; T42 cierra estos cambios de UI antes de que empiece T37. `.github/workflows/release.yml` (de T35): job que empaqueta `Spacewise-<versión>-portable-x64.zip` con los mismos `Spacewise.exe` y `spacewise-cli.exe` ya firmados, `LICENSE`, `LEEME.txt` y `README.txt` (descomprimir en una carpeta propia y vacía, cómo activar el modo portable creando `portable`, que no hay tareas programadas y cómo actualizar a mano), sin fichero `portable`; lo añade a `SHA256SUMS` y lo firma con `tauri signer sign` (`.zip.sig`). `scripts/portable/test-portable.ps1` (prueba local: descomprime en una carpeta temporal, crea `portable`, arranca el CLI con `scan` sobre un árbol de prueba y comprueba que todo lo escrito queda en `data\` y que no aparecen `%LOCALAPPDATA%\<identifier>\` ni `%APPDATA%\<identifier>\`).
  - Verification: tests de REQ-079 en `crates/cleaner/tests/data_dir.rs` con `testkit` (sin `portable`, con fichero, con carpeta, con reparse point; `data\` con una ACE que deniega la escritura, como junction, con otro dueño o con ACE de escritura para otro SID → `DataDirUnavailable`); test de ACL: `data\` creado dentro de una carpeta con «Todos: Modificar» queda sin ACE para Todos ni herencia; tests de `is_installed` (misma carpeta con otra caja → instalada; `...\Spacewise-portable`, `InstallLocation` con comillas o barra final, clave ausente → portable); test de «Borrar datos locales» con un junction dentro de `data\` hacia una carpeta de prueba que queda intacta, y en portable con datos en `%LOCALAPPDATA%` → `scheduled\` intacto; test de ajustes con versión de formato mayor → el fichero no cambia; test del CLI portable (`tasks remove-all` y `--task <id>` → error de uso; el doble del Programador no recibe ninguna llamada; con un CLI portable en marcha, `wait-idle` devuelve 0); test del updater en portable con el servidor simulado de T24 (versión mayor → aviso con `RELEASES_URL` y cero descargas del paquete; igual o anterior → nada; URL de `latest.json` distinta de la constante → no se usa); test de `webview_check` con el detector simulado (sin WebView2 → mensaje y ninguna ventana); test de componente: en portable no se renderiza la sección de programación; review de que `ShellExecuteW` solo recibe la constante; review: `rg "RegSetValue|RegSetKeyValue|RegCreateKey|RegDeleteKey|winreg::|set_value|create_subkey"` en `crates/` y `src-tauri/` sin usos y `Cargo.lock` sin crates de registro; review de `release.yml` (zip con los binarios firmados, sin `portable`, en `SHA256SUMS`, con `.sig`); `scripts/portable/test-portable.ps1` con `pesado.sh`; manual en T39 (Procmon filtrado por `Spacewise.exe`, `spacewise-cli.exe` y sus `msedgewebview2.exe` sin escrituras bajo `HKCU\Software\Spacewise`, `Run`, `Uninstall`, `HKCU\Software\Classes` ni `AppUserModelId`; `data\EBWebView` existe; `%LOCALAPPDATA%\Spacewise\` sin ajustes ni registro nuevos).
  - Depends on: T18, T20, T21, T22, T24, T32, T33, T35
  - Agent: Sonnet `medium` (implementación con plan claro sobre módulos ya hechos; la revisión de seguridad la cubre T38).

- [x] T36 — Documentación en español e inglés: README, guía de usuario, firma, privacidad, seguridad y política de divulgación (REQ-039, REQ-045, REQ-051, REQ-065)
  - Files or modules: `README.md`, `README.es.md`, `docs/guide.en.md`, `docs/guide.es.md` (incluye cómo restaurar desde la Papelera con el registro de operaciones, qué reglas son solo guía, que las unidades extraíbles y USB se escanean pero no se limpian, que `cargo-cache` instalado con `cargo install` siempre sale «versión desconocida», cómo se tratan los shims de corepack y qué significa «revocación no comprobable»), `docs/signing.en.md`, `docs/signing.es.md`, `SECURITY.md` y `SECURITY.es.md` (informes privados por GitHub Security Advisories, versiones con parches, plazos), `docs/rules/README.md` (formato del seed: `program`, `argv`, `guide_only`, semántica de patrones). Uso manual de `spacewise-cli` (ronda 3, hallazgo 8): como es de subsistema `windows`, desde `cmd.exe` o PowerShell no espera ni imprime de forma fiable; las guías documentan `start /wait spacewise-cli.exe <subcomando>` (y que `bench` imprime su JSON al adjuntarse a la consola, REQ-040) y los códigos de salida de `wait-idle`. La guía explica la versión portable: el fichero `portable`, que no tiene tareas programadas y cómo actualizarla a mano (REQ-079).
  - Verification: review de los dos idiomas con el mismo contenido; la guía de firma explica el modo prueba y el de Azure; `SECURITY.md` en los dos idiomas y los informes privados activados en el repo; `scripts/check-personal-paths.mjs` en verde; las guías en los dos idiomas traen el ejemplo `start /wait` y los códigos de salida.
  - Depends on: T35 (pasos de instalación y firma); el resto puede empezar antes
  - Agent: Haiku `medium` (redacción y traducción sobre contenido decidido).

### Fase 8 — Cierre

- [x] T37 — Revisión de diseño con `impeccable-finish-reviewer` y pulido hasta cero hallazgos materiales (REQ-017, REQ-054)
  - Files or modules: correcciones en `src/features/**` y `src/styles/**` (el dueño de cada fichero lo cede a esta tarea al cerrarse T29–T34).
  - Verification: la revisión contra `design/direction.md` y las maquetas termina sin hallazgos materiales abiertos; `axe-core` sigue en verde.
  - Depends on: T34, T42 (cambios de UI de la portable ya cerrados)
  - Agent: `impeccable-finish-reviewer` para la revisión; el pulido, Sonnet `medium`.

- [x] T38 — Revisión final de seguridad de toda la app y de la red (REQ-024, REQ-030, REQ-031, REQ-035, REQ-048, REQ-051, REQ-055, REQ-056, REQ-057, REQ-058, REQ-063, REQ-068, REQ-072, REQ-073, REQ-074, REQ-075, REQ-076, REQ-077, REQ-078, REQ-079)
  - Files or modules: solo lectura; los hallazgos vuelven a la tarea dueña del fichero; `docs/security/threat-model*.md` actualizado.
  - Verification: skill `security-audit` (revisión enfocada) o agente `personal-security-reviewer` sobre todo el repo contra el modelo de amenazas: `crates/*` (incluidos los `ffi`), `src-tauri/` (IPC, capabilities, CSP, updater, instancia única, programador de tareas), `crates/cli` (modo desatendido), `crates/cleaner/src/verify`, `crates/cleaner/src/child_env.rs` y `scripts/known-tools/` (verificación y aislamiento de herramientas), `crates/scheduler` y `hooks.nsh` (tareas, desinstalación y actualización), `src/` (texto no confiable), workflows y release; sin hallazgos abiertos; búsqueda de `cmd.exe`/`powershell.exe`, de clientes HTTP y de escrituras en `HKLM`/`HKCU`; Gitleaks y `scripts/check-personal-paths.mjs` sin hallazgos; `docs/private/` fuera del índice de git.
  - Depends on: T23, T24, T35, T36, T37, T40, T42 (va después de T37 para revisar el código ya pulido; plan-review-2, hallazgo 13)
  - Agent: `personal-security-reviewer` o la skill `security-audit` (Opus `medium`, seguridad).

- [ ] T39 — Instalador final y prueba manual guiada en la PC del usuario con mediciones de rendimiento (REQ-001, REQ-005, REQ-010, REQ-011, REQ-028, REQ-029, REQ-036, REQ-040, REQ-041, REQ-042, REQ-043, REQ-044, REQ-048, REQ-049, REQ-053, REQ-069, REQ-072, REQ-079)
  - Files or modules: `verification.md` (evidencia); sin código.
  - Verification: se **reconstruye y firma el instalador después de T37 y T38** y se prueba ese; guion paso a paso: instalar sin UAC; C: y D: visibles (C: primero); una memoria USB conectada aparece como extraíble, se escanea y sus recomendaciones no tienen botón de limpiar; escanear C: viendo el progreso y cancelar; `spacewise-cli bench C:` y `D:` tres veces (mediana; fría tras reiniciar) contra 5 min/2 min/2 min, 1 GB y 3 s; WebView2 < 500 MB en el Administrador de tareas; barra de C: frente a «Usado» de Propiedades (±0,1 GB); OneDrive «solo en línea» sin descargar; `npm cache clean --force` real con `node.exe` verificado (estado «verificada» en la vista previa, sin `cmd.exe` en el árbol de procesos); dry-run y limpieza `seguro` real a la Papelera con resumen separado y restauración de un elemento desde la Papelera con el registro; la prueba de la cuota de la Papelera con un VHD de prueba (pide admin: el usuario lo crea y monta desde una consola elevada; Spacewise sigue sin elevación) y un archivo mayor que la cuota → `NotRecycled` y el archivo sigue; una actualización instalada sobre la versión con una tarea creada → la tarea sigue; `netstat -b` filtrado por el proceso de la app y sus `msedgewebview2.exe` con actualizaciones apagadas: cero conexiones; tarea programada en modo «solo escanear y avisar» para dentro de 2 minutos con la app cerrada: corre, aparece el toast, la app muestra el resultado al abrirse y no queda ningún proceso de Spacewise entre ejecuciones; «Borrar datos locales»; desinstalar y comprobar que la carpeta `\Spacewise\` del Programador de tareas ya no existe; versión portable (REQ-079): descomprimir el zip en una carpeta, crear `portable`, escanear y limpiar un candidato `seguro`, comprobar con Procmon que no escribe en el registro de Windows y que `data\` tiene los datos y `%LOCALAPPDATA%\Spacewise\` no, que Ajustes no muestra la programación, y sin `portable` que los datos van a `%LOCALAPPDATA%`.
  - Depends on: T35, T37, T38, T42
  - Agent: la sesión principal con el usuario; los comandos pesados con `pesado.sh` y la máquina tranquila.

- [x] T43 — Un solo disco analizado a la vez: el motor conserva el último resultado terminado, un escaneo cancelado o fallido no lo borra y el disco desplazado lo dice en su Resumen (REQ-080)
  - Files or modules: estado del motor en `src-tauri/src/ipc/`, `src/features/summary/` (lista de discos y Resumen), `src/i18n/*.json`.
  - Verification: tests de `src-tauri/src/ipc/tests.rs` (cancelado y fallido conservan el resultado) y de `DriveList.test.tsx` (barra en todas las unidades, desglose solo en la que tiene resultado).
  - Depends on: T35
  - Agent: Sonnet `medium`.

### Paralelismo

Con el tope de recursos de la máquina (2 agentes de código a la vez, 3 con ≥ 14 GB libres; los comandos pesados
siempre de uno en uno con `pesado.sh`), estos grupos no comparten ficheros y pueden ir a la vez:

- **Desde el principio**: T1, T4 (solo documento) y T25 (diseño, sin código).
- **Tras T1**: T2, T3, T5, T10 y T11. T1 declara de antemano todos los `mod` de cada `lib.rs` y las dependencias
  de cada crate, así que las tareas paralelas solo tocan sus propios ficheros.
- **Tras T3**: T6 (scanner) en paralelo con T12 (rules, tras T10 y T11) y T16 (cleaner). T41 (tabla de hashes) tras T2, en paralelo con todo lo anterior; T40 tras T16 y T41.
- **En serie en el escáner**: T6 → T7 → T8 → T9 (puerta de rendimiento).
- **Tras T8 y T12**: T13; luego T14 → T15 → T17 (con T16 y T40 ya hechos) → T18 (CLI, tras T9) → T19.
- **Backend**: T20 → T21 → T22 (crate `scheduler`, `tasks remove-all` e IPC de programación) → T23; T24 en paralelo con T22 y T23.
- **Diseño**: T25 → T26 → T27 corren en paralelo con las fases 0–4.
- **UI, tras T9, T23 y T27**: T28; luego T29, T30 y T31 en paralelo; T32 cuando además esté T24; T33 cuando además esté T22.
- **Cierre**: T35 (tras T18, T22, T24 y T41) y T36 en paralelo; T42 (portable) tras T35, T32 y T33, en paralelo con T36; T37 empieza cuando T42 cierra sus cambios de `src/features/` (T36 cierra sus pasos de instalación al terminar
  T35); T37 y después T38, que revisa el código ya pulido; T39 al final.
- **Adelantos (2026-12-02, para paralelizar al máximo)**: T15, T21 y T22 empiezan antes de que cierren sus
  dependencias, solo con la parte que no las necesita y en sus propios ficheros. T15 escribe `recycle.rs` y
  `delete.rs` sin llamar todavía a la revalidación de T14; T21 escribe `settings.rs`, `data_dir.rs`, `logging.rs` y
  la instancia única sin exponerlos por IPC (T20); T22 escribe el crate `scheduler` sin el subcomando `tasks` de la
  CLI (T18). El cableado pendiente de cada una se hace cuando cierra su dependencia, y la tarea no se marca hecha
  hasta entonces. Tras T9 y T14 se adelantan también T20 (arranque, ajustes, escaneo, exploración y recomendaciones,
  capabilities, CSP, WebView2 y DLL; sin los comandos de limpieza, que esperan a T17 y T19) y T24 (`updater.rs` y el
  script de la clave, sin generarla ni cablearlo).
- **Cesiones de ficheros**: T16 cede `crates/cleaner/src/command.rs` a T40; T9 cede `crates/cli/src/main.rs` a
  T18, y T18 a T22 el registro del subcomando `tasks`. Para la portable, T21 cede `src-tauri/src/data_dir.rs` y
  `settings.rs`, T20 y T18 la rutina de DLL de sus `main.rs`, T18 y T22 `crates/cli/src/main.rs`,
  `crates/cli/src/scheduled.rs` y los IPC de programación, T24 `updater.rs`, T32 y T33 sus carpetas de
  `src/features/`, y T35 `release.yml` y `.cargo/config.toml` a T42 al cerrarse.

## Dependencias nuevas previstas

Cada una pasa por Socket (depscore) **antes** de añadirla; por debajo de 0,7 se busca alternativa o se implementa
a mano. Versiones exactas (`=x.y.z` en Cargo, sin `^`/`~` en `package.json`). La columna «Socket» se rellena al
añadirla (REQ-047).

| Dependencia | Ecosistema | Tarea | Motivo | Socket |
| --- | --- | --- | --- | --- |
| `windows` | crate | T3, T5–T18, T20, T22, T40 | APIs Win32 (FS, IOCTL, COM `IFileOperation`, `ITaskService` e `IFileSaveDialog`, Shell, DLL, `WinVerifyTrust`, CNG `BCryptHash`, mutex con nombre, notificaciones toast de WinRT) | `windows` 0.101.0: mínimo 0,93 (calidad), resto ≥ 1,00 (2026-12-02) |
| `rayon` | crate | T6 | paralelismo por directorio con robo de trabajo | `rayon` 1.12.0: mínimo 0,93 (calidad), resto ≥ 0,99 (2026-12-02) |
| `serde`, `serde_json` | crate | T8, T11, T17, T20, T21 | seed de reglas, DTO hacia la UI, JSON Lines, ajustes | `serde` 1.0.229 y `serde_json` 1.0.154: mínimo 0,81 / 0,82 (cadena de suministro), resto ≥ 0,93 (2026-12-02) |
| `thiserror` | crate | todos los crates | errores tipados | 2.0.21: mínimo 0,79 (cadena de suministro), resto ≥ 0,93 (2026-12-02) |
| `tracing`, `tracing-subscriber` | crate | T21 | log de diagnóstico local (rotación de 10 MB propia) | `tracing` 0.1.44 y `tracing-subscriber` 0.3.23: mínimo 0,93 / 0,93 (calidad), resto ≥ 0,98 (2026-12-02) |
| `clap` | crate | T9, T18 | argumentos de `spacewise-cli` | `clap` 4.6.10: mínimo 0,93 (calidad), resto ≥ 0,99 (2026-12-02) |
| `tauri`, `tauri-build` | crate | T1, T20 | app de escritorio | `tauri` 2.13.0 y `tauri-build` 2.8.0: mínimo 0,80 (cadena de suministro) / 0,93 (calidad), resto ≥ 0,96 (2026-12-02) |
| `tauri-plugin-updater` | crate | T24 | actualizaciones firmadas desde GitHub Releases | `tauri-plugin-updater` 2.14.1 con `default-features = false` y `native-tls` (Schannel): mínimo 0,85 (cadena de suministro), resto ≥ 1,00 (2026-12-02). Con su TLS por defecto (`rustls`) entraba `ring` 0.17.14 con 0,47 de cadena de suministro; con `native-tls` no entra, y OpenSSL y `vcpkg` (0,46) solo están en el lock para otros sistemas, no se compilan en Windows |
| `tauri-plugin-process` | crate | T24 | reiniciar tras instalar una actualización | `tauri-plugin-process` 2.4.0: mínimo 0,89 (cadena de suministro), resto ≥ 1,00 (2026-12-02) |
| `tauri-plugin-single-instance` | crate | T21 | instancia única | `tauri-plugin-single-instance` 2.3.2: mínimo 0,93 (calidad), resto ≥ 0,99; transitivas nuevas ≥ 0,81 (2026-12-02) |
| `tempfile` | crate (dev) | T3 | árboles sintéticos en directorio temporal (vía `testkit`) | `tempfile` 3.27.0: mínimo 0,93 (calidad), resto ≥ 0,98 (2026-12-02) |
| `react`, `react-dom` | npm | T1, T28 | UI | `react` 19.3.1 y `react-dom` 19.3.1: mínimo 0,83 (calidad) / 0,92 (calidad), resto ≥ 0,97 (2026-12-02) |
| `@tauri-apps/api` | npm | T20 | puente IPC | `@tauri-apps/api` 2.13.0: mínimo 0,89 (calidad), resto ≥ 0,97 (2026-12-02) |
| `@tauri-apps/plugin-updater`, `@tauri-apps/plugin-process` | npm | T24, T32 | diálogo de actualización y reinicio | sin versión aún (las últimas consultadas son 2.14.1 y 2.4.0): mínimo 0,98 (mantenimiento) / 0,93 (mantenimiento), resto ≥ 0,97 (2026-12-02) |
| `d3-hierarchy` | npm | T30 | layout de sunburst/treemap (render SVG propio) | sin versión aún (la última consultada es 3.1.3): mínimo 0,76 (calidad), resto ≥ 0,86 (2026-12-02) |
| `zustand` | npm | T28 | estado global pequeño (alternativa: React context, sin dependencia) | sin versión aún (la última consultada es 5.1.0): mínimo 0,91 (mantenimiento), resto ≥ 1,00 (2026-12-02) |
| `vite`, `@vitejs/plugin-react`, `typescript` | npm (dev) | T1 | build y tipos | `vite` 8.4.0, `@vitejs/plugin-react` 6.3.0 y `typescript` 6.0.3: mínimo 0,82 (calidad) / 0,95 (mantenimiento) / 0,89 (calidad), resto ≥ 0,90 (2026-12-02) |
| `@tauri-apps/cli` | npm (dev) | T1, T35 | `tauri dev/build` | `@tauri-apps/cli` 2.13.0: mínimo 0,88 (calidad), resto ≥ 0,91 (2026-12-02) |
| `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/user-event` | npm (dev) | T28–T32 | tests de componente | `vitest` 5.1.2, `jsdom` 31.0.1, `@testing-library/react` 16.3.3 y `@testing-library/user-event` 14.6.13: mínimo 0,79 (calidad) / 0,80 (licencia) / 0,87 (mantenimiento) / 0,96 (mantenimiento), resto ≥ 0,96 (2026-12-02) |
| `eslint`, `typescript-eslint`, `eslint-plugin-react`, `eslint-plugin-react-hooks`, `eslint-plugin-jsx-a11y`, `prettier` | npm (dev) | T1, T28 | lint (incluida `react/no-danger`) y formato | `eslint` 10.16.0, `typescript-eslint` 8.74.0, `eslint-plugin-react` 7.37.5, `eslint-plugin-react-hooks` 7.1.1, `eslint-plugin-jsx-a11y` 6.10.2 y `prettier` 3.10.1: mínimo 0,96 (mantenimiento) / 0,74 (calidad) / 0,81 (mantenimiento) / 0,96 (mantenimiento) / 0,84 (mantenimiento) / 0,96 (mantenimiento), resto ≥ 0,97 (2026-12-02) |
| `@playwright/test`, `@axe-core/playwright` | npm (dev) | T1, T34 | end-to-end, rendimiento en navegador real y accesibilidad; el navegador se instala con `pnpm exec playwright install chromium` (en CI, T2) | `@playwright/test` 1.65.1 y `@axe-core/playwright` 4.14.1: mínimo 0,99 (mantenimiento y calidad) / 0,70 (licencia), resto ≥ 0,99 (2026-12-02) |
| `cargo-deny` | herramienta (CI) | T2 | advisories, licencias y fuentes de crates (alternativa: `cargo-audit`) | sin versión aún (la última consultada es 0.18.3): mínimo 0,93 (calidad), resto ≥ 0,95 (2026-12-02) |
| `cargo-cyclonedx`, `@cyclonedx/cyclonedx-npm` | herramienta (CI) | T35 | SBOM CycloneDX de la release | herramientas de CI sin versión aún (últimas consultadas: `cargo-cyclonedx` 0.5.7 y `@cyclonedx/cyclonedx-npm` 7.0.1): mínimo 0,93 (calidad) / 0,80 (licencia), resto ≥ 0,95 (2026-12-02) |

Descartadas a propósito: crates genéricos de recorrido (`walkdir`, `jwalk`) porque no dan `FileId` ni
`AllocationSize` sin abrir archivos; crates de JSON Schema (validación con tipos `serde` y en `build.rs`); i18n de
terceros (catálogos JSON propios con tipos); crates MFT/USN (fase 2); `which` y similares (la búsqueda de `.exe` en
el `PATH` es propia, REQ-024); plugins de Tauri `fs`, `shell`, `http` y `opener` (REQ-057); crates de hash (`sha2`) y de Authenticode (se usan CNG y `WinVerifyTrust` del sistema); el script de T41 usa solo módulos incorporados de Node. La
internacionalización y la rotación del log se implementan a mano. `allowBuilds` empieza como `{}` explícito; T1
comprueba con `vite build` que `esbuild` funciona sin su script; si no, se añade solo `esbuild: true` y se anota
aquí.

## Test strategy

- Unit: lógica pura con entradas simuladas (estrategia por tipo de disco, clasificación de nube por atributos,
  poda, categorías, resolvedor de marcadores, políticas de riesgo y de borrado definitivo, preselección); tests de
  componente con Vitest + Testing Library sobre el cliente IPC simulado.
- Integration: el motor contra árboles sintéticos creados en un `tempfile::TempDir` en el disco del sistema
  (NTFS): hardlinks (`CreateHardLinkW`), junctions (`FSCTL_SET_REPARSE_POINT`, sin admin), symlinks solo si el
  modo desarrollador lo permite (si no, el test se marca ignorado con el motivo), sparse (`FSCTL_SET_SPARSE`),
  comprimidos (`FSCTL_SET_COMPRESSION`), ACL denegadas y rutas largas. **El limpiador nunca toca rutas reales del
  usuario**: todos los tests de `cleaner`, `cli` y `src-tauri` usan el entorno inyectado y la guarda de sandbox de
  `crates/testkit` (feature `sandbox`), que entra en pánico si una ruta final queda fuera del `TempDir`; vaciar la
  Papelera va detrás del trait `RecycleBin`, el Programador de tareas detrás de `TaskScheduler` y los toasts detrás
  de `Notifier`, con dobles en los tests; la lista protegida se prueba con la función de decisión, no intentando borrar; la
  Papelera se prueba con archivos creados en el `TempDir` y se restaura o vacía solo lo que el test envió.
  Contrato IPC con fixtures JSON compartidos entre Rust y TS.
- End-to-end or manual: Playwright + `@axe-core/playwright` contra la UI con datos simulados, incluido el rendimiento de
  REQ-042 en navegador real y nombres de archivo maliciosos (T34); puerta de rendimiento en el C: real (T9); prueba
  manual guiada en la PC del usuario con el instalador real (T39), incluidos rendimiento, OneDrive, red, Papelera y
  tareas programadas.
- Security and secret scanning: Gitleaks en CI y antes de publicar; `cargo deny check` y `pnpm audit` en CI;
  modelo de amenazas (T4); checkpoints de `personal-security-reviewer` tras el limpiador y el CLI (T19) y tras el
  IPC y la programación (T23); revisión final de toda la app con `security-audit` o `personal-security-reviewer`
  (T38); `personal-security-check` antes de cada commit con dependencias nuevas; tabla de
  Socket completa.

## Comandos de proyecto propuestos

Para `.sdd/project.json` (no se escribe en este cambio). Todos los pesados se lanzan con
`bash ~/.claude/scripts/pesado.sh <comando>`.

| Clave | Comando |
| --- | --- |
| build | `pnpm tauri build` (instalador completo); build rápido de comprobación: `cargo build --workspace && pnpm vite build` |
| test | `cargo test --workspace` y `pnpm vitest run --maxWorkers=2` |
| e2e | `pnpm playwright test --workers=1` |
| lint | `cargo clippy --workspace --all-targets -- -D warnings` y `pnpm eslint . --max-warnings 0` |
| format | `cargo fmt --all -- --check` y `pnpm prettier --check .` |
| typecheck | `pnpm tsc -b --noEmit` |
| supply-chain | `node scripts/check-exact-versions.mjs`, `check-i18n-keys.mjs`, `check-personal-paths.mjs`, `check-workflows.mjs` y `check-unsafe.mjs` (ligeros, sin cerrojo); `cargo deny check` y `pnpm audit --audit-level=moderate` |

## Migration and compatibility

- Proyecto nuevo: no hay datos ni usuarios que migrar.
- Windows 10 22H2 (19045) o posterior y Windows 11, solo x64 (REQ-053); WebView2 por usuario si falta.
- Los datos locales llevan un campo `schema_version` (ajustes y registro) para migraciones futuras.
- Distribución: GitHub Releases del repo público con `latest.json` del updater. Hasta que el usuario decida pagar
  Azure Artifact Signing, las versiones publicadas no llevan firma de producción y SmartScreen avisará; las notas
  de versión lo dicen (REQ-045). Decisión del 2026-12-02: arrancar con la opción gratuita (sin firma de pago;
  firma de actualizaciones de Tauri sí); SignPath Foundation, a valorar con el repo público.
- Rollback: el updater solo instala con confirmación; una versión mala se retira de la release `latest` y el
  usuario reinstala la anterior desde Releases.

## Riesgos del plan y mitigación

| Riesgo | Mitigación |
| --- | --- |
| No se alcanzan 5 min en C: sin MFT | T9 es una puerta temprana (tras T8, antes de la UI) medida en el C: real en solo lectura; fallback `NtQueryDirectoryFile` con buffer grande y ajuste de hilos; si aun así no llega, la tarea se para y se renegocia con el usuario (la MFT exige admin y choca con REQ-036) |
| Memoria > 1 GB con ~5 M entradas | árbol compacto desde T8 (nombres en arena, índices `u32`), poda temprana de nodos pequeños tras agregar; medido en T9 |
| `IFileOperation` y COM en hilos de `rayon` | el reciclado corre en un hilo STA dedicado con cola; test de integración en T15 |
| La Papelera borra para siempre lo que supera su cuota | `IFileOperationProgressSink` o `FOF_WANTNUKEWARNING` cancelan ese elemento → `NotRecycled` (REQ-028); test con el aviso simulado en T15 y prueba real con VHD (pide admin) en T39 |
| Un error del limpiador o del backend borra datos reales en tests | entorno y raíz inyectados; guarda de sandbox de `testkit` que entra en pánico fuera del `TempDir` en `cleaner`, `src-tauri` y `cli`; la Papelera real detrás del trait `RecycleBin`; checkpoints T19 y T23; dry-run primero en la prueba manual |
| La UI cuela rutas o el borrado definitivo por IPC | `run_cleanup` solo recibe `plan_id` e ids; la regla se busca por id en el seed incrustado (REQ-026, REQ-050); capabilities sin plugins (REQ-057) |
| Una variable vacía o un marcador mal puesto ensancha la raíz de una regla | validación de raíces en T12 (absoluta, profundidad mínima, no raíz ni perfil ni antecesora de protegida), también para Ajustes (REQ-020) |
| TOCTOU: la ruta cambia entre la vista previa y el borrado | revalidación por handle con `(VolumeSerial, FileId)`, mismo volumen y normalización común (REQ-031, T10 y T14); borrado definitivo sobre el mismo handle (T15) |
| Un `.cmd` del `PATH` ejecuta código arbitrario (BatBadBut) o una herramienta está suplantada | búsqueda propia solo en directorios absolutos del `PATH`; las herramientas JS se lanzan con `node.exe` + JS de entrada, nunca por su `.cmd`; firma Authenticode con publisher esperado o hash de la tabla incrustada; «no confiable» nunca se lanza (REQ-024, REQ-073 a REQ-076; T16, T40, T41) |
| La tabla de hashes se queda vieja y todo sale «versión desconocida» | `known-tools.yml` propone versiones nuevas (con 7 días de antigüedad) en un PR revisado, hasta las 10 últimas (T41); en manual se confirma por hash; en desatendido solo se salta esa regla |
| Nombre de archivo malicioso en la UI (XSS, bidi) | CSP estricta, sin `innerHTML`, `untrusted-text` en todos los sitios y test con nombres maliciosos (REQ-056, T28 y T34) |
| Symlinks de prueba exigen modo desarrollador | junctions sin admin cubren el caso principal; los tests de symlink se ignoran con motivo si no hay privilegio |
| La dirección visual se retrasa y bloquea la UI | T25–T27 empiezan en paralelo con la fase 0; las fases 1–4 no dependen de ella; la UI se desarrolla contra el cliente simulado |
| Dependencia con puntuación de Socket < 0,7 | alternativa o implementación propia (ya previstas: i18n, log rotado, validación del seed, resolución de `PATH`) |
| Dependencia o Action comprometida | versiones exactas, lockfiles, `cargo deny` y `pnpm audit` en CI, Actions fijadas por SHA, `GITHUB_TOKEN` mínimo, SBOM y `SHA256SUMS` (REQ-063) |
| Falsos positivos de antivirus y SmartScreen sin firma de producción | firma de prueba en desarrollo, binarios reproducibles en CI, nota en la release; Azure Artifact Signing cuando el usuario decida |
| Repo público con datos personales | el inventario vive en `docs/private/` (en `.gitignore`); `.sdd/` y `docs/` saneados con `%USERPROFILE%`/`<user>`; comprobación en T1 antes del primer commit y `check-personal-paths.mjs` en CI (T2); Gitleaks |
| El endpoint de GitHub redirige a otro dominio de descarga | el updater (en Rust) solo habla HTTPS con el endpoint fijo; las redirecciones de la descarga no se filtran por dominio (riesgo aceptado, T23 A3), y la integridad la garantiza la firma minisign del paquete, no la lista de dominios (REQ-058); la CSP no admite ningún dominio remoto: `connect-src ipc: http://ipc.localhost` (REQ-048, REQ-056) |
| WebView2 abre conexiones propias | `additionalBrowserArgs` en T20 y `netstat -b` por proceso en T39 (REQ-048) |
| Cambios en el seed rompen el recuento 30 (25 = 18 + 7, más 5 de guía) / 17 y las 14 reglas con borrado definitivo | el test de T13 fija los recuentos (revalidados con script en la ronda 2) y `build.rs` valida el esquema; un cambio en el seed obliga a actualizar test y spec a la vez |
| El proceso hijo hereda variables, carpeta de trabajo o configuración de proyecto y ejecuta código ajeno (`NODE_OPTIONS`, `DOTNET_STARTUP_HOOKS`, `global.json`, `.yarnrc`, `packageManager`, `.pth`) | entorno de lista blanca, carpeta de trabajo vacía propia, comprobación de `global.json` antes de `dotnet`, `python -I -S -B` con `pycache_prefix` propio; un test por variable (REQ-077, T16); residuales en el modelo de amenazas (T4) |
| Un fichero del paquete distinto del JS de entrada está manipulado | hash del paquete completo con la lista de ficheros del tarball; fichero de más o de menos → «no confiable» (REQ-074, T40, T41) |
| Corepack o nvm4w ponen un shim o un enlace en el `PATH` | ruta final con `GetFinalPathNameByHandleW`; corepack nunca se lanza y su caché se verifica con la misma tabla (REQ-073, REQ-074, T40) |
| La tabla de hashes se envenena con una versión recién publicada o cambia entre ejecuciones | lista de versiones fijada y versionada, al menos 7 días de antigüedad, PR sin auto-merge revisado por una persona, release que regenera desde la lista fijada y compara (REQ-075, T41, T35) |
| La limpieza manual y la programada se solapan | mutex con nombre por usuario; `IgnoreNew` en la tarea; `history.json` y la rotación solo con el mutex (REQ-067, REQ-078, T17, T18, T22) |
| Una actualización borra las tareas o sobrescribe un CLI en marcha | el gancho no borra tareas en modo actualización; el CLI toma `cli-running` toda su vida y el gancho ejecuta `spacewise-cli.exe wait-idle --timeout 60 --kill-on-timeout` (binario firmado, sin plugins) antes de copiar; test del gancho en T35 y de `wait-idle` en T18 (REQ-072) |
| Se limpia por error en un disco USB | clase `Removable` desde T5; candidatos solo informativos (T13) y rechazo en la revalidación (T14) (REQ-001, REQ-022, REQ-031) |
| Una tarea programada borra sin nadie delante | modo por defecto «solo escanear y avisar»; en «limpiar» solo reglas `seguro` elegidas, siempre a la Papelera, nunca borrado definitivo, comandos solo «verificados», freno relativo por regla (3x la mediana y > 1 GB) y la misma revalidación (REQ-068, T18); checkpoint T19 |
| La tarea programada lanza un binario sustituido | ruta absoluta del CLI en la carpeta por usuario sin escritura de otros, binario firmado, ruta revalidada al actualizar, misma política de DLL (REQ-070, T22, T35) |
| Una tarea programada exige un proceso residente o admin | tarea del usuario con `TASK_LOGON_INTERACTIVE_TOKEN` y `LeastPrivilege` lanzando `spacewise-cli`; sin servicio ni inicio automático (REQ-067, REQ-072) |

## Plan review

- [ ] Every requirement maps to at least one task and verification step.
- [ ] Risky or destructive operations have safeguards and rollback.
- [ ] Dependencies and configuration changes are explicit.
- [ ] The plan does not include unrelated work.

## Plan review — ronda 1

Hallazgos de `plan-review-1.md` (2026-12-02) y dónde quedan resueltos. La ronda renumeró las tareas (T1–T39).

| Hallazgo | Resolución |
| --- | --- |
| B1 — rutas o borrado definitivo colados por IPC | REQ-026 y REQ-050 en spec; plan guardado con id en T17; `run_cleanup(plan_id, candidate_ids, permanent_ids)` sin rutas ni flags y validación en T20; la regla se busca por id en el seed incrustado (T13, T14); capabilities solo con comandos propios (T20, REQ-057) |
| B2 — una variable vacía o un marcador ensancha la raíz | REQ-020 (semántica de `*` y llaves, validación de raíces, también para Ajustes); T12 con tests de entorno vacío, `C:\` y perfil; T21 valida los ajustes con `rules::resolve` |
| B3 — la Papelera borra para siempre lo que supera su cuota | REQ-028; T15 con `IFileOperationProgressSink`/`FOF_WANTNUKEWARNING` y test en VHD (`testkit`, T3); manual de respaldo en T39 |
| B4 — comando del seed en texto libre | seed con `program` + `argv` en 8 reglas y `guide_only: true` en 14 (tras la ronda 1b); REQ-019 y T11 validan en `build.rs`; recuento revalidado en REQ-022 y T13 (30 accionables = 25 ejecutables + 5 guía; 17 informativas) |
| B5 — tests fuera de `cleaner` tocan rutas reales | crate `testkit` con guarda de sandbox que entra en pánico (T3), usada en `cleaner`, `cli` y `src-tauri`; entorno y raíz inyectados (T17); traits `RecycleBin`, `TaskScheduler` y `Notifier` con dobles |
| B6 — datos personales en el repo público | `docs/research/disk-inventory.md` → `docs/private/disk-inventory.md`, en `.gitignore`; nombre real sustituido en `docs/research/research-state-of-art.md`; REQ-051; comprobación en T1 antes del primer commit y `check-personal-paths.mjs` en CI (T2); T10 saca rutas del entorno |
| I7 — TOCTOU | REQ-031 (`(VolumeSerial, FileId)`, mismo volumen, normalización común, ADS); `rules::normalize` en T10; revalidación en T14; borrado POSIX sobre el mismo handle en T15 |
| I8 — reparse points y nube | REQ-003 y REQ-033 (decisión por etiqueta, `RECALL_ON_OPEN`, `SyncRootManager`, carpetas con descendientes de nube); T6, T10 y T14 |
| I9 — `FILE_ID_EXTD_DIR_INFO` sin número de enlaces | REQ-021 y T13 (apertura solo de candidatos con `FILE_READ_ATTRIBUTES`, sin nube, atribución determinista; test con enlace fuera de la raíz); T7 fija la atribución |
| I10 — `npm`, `pnpm`, `yarn`, `ng` son `.cmd` | primero se dejaron como guía; la ronda 1b lo cambia: se ejecutan sin su `.cmd`, con `node.exe` + JS de entrada (REQ-024, REQ-074; T16) |
| I11 — rendimiento medido tarde | T9 es una puerta temprana tras T8 en el C: real, con fallback `NtQueryDirectoryFile` y parada para renegociar; arena e índices `u32` en T8; la referencia «T29» ya no existe (la medida final es T39) |
| I12 — WebView2 abre conexiones propias | REQ-048 (`additionalBrowserArgs`); T20 y `netstat -b` por proceso en T39 |
| I13 — falta UI de progreso y cancelación y la acción oficial | T29 (progreso y «Cancelar»), T31 (guía con «Copiar» y `ms-settings:` de lista cerrada); REQ-022 |
| I14 — orden de tareas | clave del updater generada en T24 (antes en el instalador); T14 depende de T11 y T13; checkpoint de seguridad T19 justo tras el limpiador y el CLI |
| I15 — tareas demasiado grandes | el antiguo T11 se parte en T14 (revalidación y decisión) y T15 (Papelera y borrado); el antiguo T14 en T20 (IPC y estado) y T21 (ajustes, log e instancia única); crate `testkit` en T3 |
| M16 — «T16» en el enfoque | corregido: la aprobación del diseño es T25 |
| M17 — puerta de diseño comprobable e instalador final | marca `design/APPROVED` con fecha que T26–T28 comprueban; T39 reconstruye y firma el instalador después de T37 y T38 |
| M18 — módulos de `lib.rs` | T1 declara todos los `mod` de antemano |
| M19 — dependencias de prueba y auditoría | `@playwright/test`, `@axe-core/playwright` y `playwright install` (T1, T2, T34); `allowBuilds: {}` explícito comprobado con `vite build` (T1); `cargo-deny` en CI (T2) |
| M20 — detalles de verificación | 200 ms medidos en Playwright (REQ-042, T34); REQ-019 en `build.rs` (T11); REQ-009 con `FSCTL_SET_COMPRESSION`; plan B de `AllocationSize` en T7; restaurar desde la Papelera con la ruta original del registro (T17, T31, guía en T36, manual en T39) |
| S — seguridad de toda la app (petición del usuario) | grupo «Seguridad de la aplicación», REQ-055 a REQ-065: modelo de amenazas temprano (T4); WebView endurecido y texto escapado (T20, T28, T34); Tauri con mínimo privilegio (T20); updater sin downgrade y solo HTTPS (T24); DLL, CFG y ASLR (T1, T20, T35); datos locales con ACL y rotación (T17, T21); `unsafe` acotado, sin `unwrap` y límites ante árboles patológicos (T1, T2, T6, T20); entrada no confiable con límites (T11, T21); cadena de suministro (T2, T35); instancia única (T21); `SECURITY.md` (T36); checkpoints T19 y T23 y revisión final T38 con `security-audit` o `personal-security-reviewer` |
| P — tareas programadas (petición del usuario) | grupo «Limpieza programada sin proceso residente», REQ-066 a REQ-072, fuera de los Non-goals: `spacewise-cli` headless separado del bench (T9 → T18) con política desatendida, resultado y toast; Programador de tareas con `ITaskService`, tarea del usuario con `TASK_LOGON_INTERACTIVE_TOKEN` (S4U descartado: exige el derecho de inicio de sesión por lotes y no permite el toast) en T22; UI de Ajustes de programación en T33; el tope fijo de GB se sustituyó en la ronda 1b por un freno relativo; instalador con el CLI firmado, AppUserModelID y borrado de tareas al desinstalar (T35); revisión en T19, T23 y T38; manual en T39 |
| 1b.1 — los `.cmd` sí se ejecutan (decisión del usuario) | REQ-024 y REQ-022: herramientas de la lista permitida con `argv` fijo compilado, búsqueda solo en directorios absolutos del `PATH`, vista previa con ruta absoluta y línea exacta, sin shell, sin handles heredados, sin consola y con tiempo máximo; `npm`, `pnpm`, `yarn` y `ng` vía `node.exe` (REQ-074); seed con `program`/`argv` en `angular-cache` (con `cwd_levels_up: 2`), `npm-cache`, `pnpm-store-prune` y `yarn-cache`; recuento 25 ejecutables + 5 guía + 17 informativas; T11, T13, T16, T31 |
| 1b.2 — freno relativo de las tareas programadas (decisión del usuario) | REQ-068 y REQ-071: mediana por regla de las últimas N = 5 ejecuciones en `scheduled\history.json`, se salta la regla que va a mover más de 3x y más de 1 GB, las demás siguen, primera ejecución contra la vista previa, configurable y desactivable; T18 y T33 |
| 1b.3 — verificación de las herramientas externas (idea del usuario) | grupo nuevo REQ-073 a REQ-076: Authenticode con publisher esperado o hash (T40), herramientas JS con `node.exe` y hash del JS de entrada y `package.json` (T16, T40), tabla incrustada generada por CI sin red en tiempo de ejecución (T41, regenerada en T35), tres estados con su conducta en manual y desatendido (T40, T31, T18); alcance honesto en el modelo de amenazas (REQ-055, T4); el modo desatendido ya puede ejecutar comandos «verificados» de reglas `seguro` (REQ-068); revisión en T38 |

## Plan review — ronda 2

Hallazgos de `plan-review-2.md` (2026-12-02) y dónde quedan resueltos. Recuentos del seed revalidados con un
script de Node sobre `docs/rules/disk-rules-seed.json` tras cambiar `angular-cache`: 47 reglas; 30 accionables =
25 ejecutables (18 `delete`/`recycle` + 7 `command` con `program`/`argv`) + 5 solo guía; 17 informativas; 14
`guide_only` en todo el seed; 14 reglas accionables `delete`/`recycle` admiten borrado definitivo (antes 13).
REQ nuevos: REQ-077 (entorno, carpeta de trabajo y configuración del proceso hijo) y REQ-078 (una sola limpieza
a la vez). Sin tareas nuevas: el trabajo cabe en las existentes (T16, T17, T18, T22, T35, T40, T41) y el crate
nuevo `crates/scheduler` es de T22.

| Hallazgo | Resolución |
| --- | --- |
| 1 — verificación JS saltable modificando un `lib\*.js` (blocking) | REQ-074 y REQ-075: la tabla guarda la lista ordenada de rutas del paquete completo con su SHA-256, sacada del tarball o del wheel; el verificador recorre la carpeta sin seguir reparse points y rechaza ficheros de más, de menos o distintos; también `pip` (`site-packages\pip\`, sin `__pycache__`); T40 (`verify/package.rs`) y T41 |
| 2 — el hijo hereda entorno, carpeta de trabajo y configuración (blocking) | REQ-077 nuevo: entorno de lista blanca por herramienta con `YARN_IGNORE_PATH=1` y `npm_config_manage_package_manager_versions=false`, carpeta de trabajo vacía propia por lanzamiento, comprobación de `global.json` antes de `dotnet`, `python.exe -I -S -B -X pycache_prefix` con `-c` fijo (sin `-m pip` desde la carpeta actual, sin `.pth` ni `sitecustomize`); un test por variable; T16 (`child_env.rs`); residuales en REQ-055 y T4; checkpoint T19 |
| 3 — `ng` ejecuta el `@angular/cli` local sin verificar (blocking) | decisión del usuario aplicada: en el seed, `angular-cache` pasa a `method: delete` sin `program`/`argv`/`cwd_levels_up`; `ng` sale de la lista permitida (REQ-024, REQ-074, T16); el esquema ya no admite `cwd_levels_up` (REQ-019, T11); la regla exige `angular.json` junto a `.angular` (REQ-025, T13); recuentos actualizados en REQ-019, REQ-022, REQ-050, T11, T13 y la tabla de riesgos |
| 4 — corepack y nvm4w (important) | REQ-073: ruta final con `GetFinalPathNameByHandleW` antes de verificar y lanzar (fixture de nvm4w); REQ-074 y «Approach»: los shims de corepack no se lanzan, se verifica el paquete real de su caché con la tabla de paquete completo; ausente → «versión desconocida», versión conocida que no cuadra → «no confiable» (por coherencia con REQ-076, se aparta en ese punto de la recomendación); T40 (`verify/final_path.rs`, `verify/corepack.rs`) con tests de fixture de los casos |
| 5 — tabla no determinista y envenenable (important) | REQ-075: `scripts/known-tools/versions.json` fijado y versionado, versiones con al menos 7 días, PR sin auto-merge revisado por una persona, release con `update.mjs --check` contra la lista fijada; T41 (`propose.mjs`, `update.mjs`) y T35 |
| 6 — permisos de `known-tools.yml` (important) | REQ-063: `contents: write` y `pull-requests: write` solo en el job que abre el PR; CI a mano con `workflow_dispatch` porque un PR de `GITHUB_TOKEN` no la dispara; T41, T2 (`ci.yml` con `workflow_dispatch` y `check-workflows.mjs` que acepta solo esos dos jobs con escritura) |
| 7 — desinstalador y tareas (important) | REQ-066, REQ-067 y REQ-072: crate `crates/scheduler` sin Tauri y `spacewise-cli tasks remove-all` (T22); `hooks.nsh` no borra tareas en modo actualización y espera (60 s) o termina el CLI antes de copiar; T35 depende de T18 y T22 y prueba el gancho en modo actualización (`scripts/installer/test-update-hook.ps1`); manual en T39 |
| 8 — definición completa de la tarea (important) | REQ-067: `IgnoreNew`, `ExecutionTimeLimit` (2 h), batería, `Hidden` y CLI con subsistema `windows` (+ `AttachConsole` para uso en terminal) en T18 y T22; REQ-078 nuevo: mutex con nombre por usuario que protege `history.json`, el registro y su rotación (T17 `lock.rs`, T18, T20 `Busy`, T31) |
| 9 — rutas por IPC en `export_oplog` y confirmación de «versión desconocida» (important) | REQ-034: `export_oplog()` sin argumentos con `IFileSaveDialog` desde Rust; REQ-076: `confirm_unknown_tool(plan_id, tool_id)` sin rutas ni hashes; T20 y T31 |
| 10 — revocación desconocida en modo solo caché (important) | decisión de la sesión aplicada: REQ-073 y REQ-076 (firma válida con revocación no comprobable = «versión desconocida» con su motivo; manual pregunta, desatendido salta); test con doble de `WinVerifyTrust` en T40 |
| 11 — la CSP sobra GitHub (minor) | REQ-048 y REQ-056: `connect-src ipc: http://ipc.localhost`; T20, «Approach» y tabla de riesgos |
| 12 — test del borrado definitivo (minor) | REQ-050: solo reglas accionables `delete`/`recycle` con `seguro` + `regenerates`; el test fija las 14 (revalidado tras el cambio de `angular-cache`, antes 13) y comprueba que las 5 `command` con esas condiciones no lo ofrecen; T13 |
| 13 — orden y alcance (minor) | T16 cede `command.rs` a T40 (y «Paralelismo», cesiones); T38 depende de T37; la prueba de cuota con VHD pide admin: sale de `testkit` (T3) y de los tests de T15 y queda en la manual de T39 (REQ-028); `cargo-cache` de `cargo install` siempre «versión desconocida» (REQ-073, T41, guía de T36) |
| 14 — discos (minor) | decisión del usuario aplicada: REQ-001 (fijas y extraíbles/USB se listan y escanean; red, CD y RAM fuera), REQ-022 (candidatos de extraíbles solo informativos), REQ-031 (rechazo en volumen no fijo), escenario «varios discos» y Non-goals; T5, T13, T14, T31, T36 y T39. Release: REQ-044 (el certificado de prueba nunca entra en CI ni se publica como firma definitiva); T35 |

## Plan review — ronda 3

Hallazgos de `plan-review-3.md` (2026-12-02) y dónde quedan resueltos. Sin REQ ni tareas nuevas. Los recuentos del
seed no cambian.

| Hallazgo | Resolución |
| --- | --- |
| 1 — Python y .NET por usuario ejecutan código sin verificar (blocking) | REQ-074 y REQ-077: si la carpeta de la herramienta, su `Lib\` o su `sdk\` admite escritura del usuario actual → «versión desconocida» con motivo; `verify/acl.rs` y fixtures de ACL en T40; REQ-055 lo refleja |
| 2 — orden de `sys.path` (important) | REQ-077: `sys.path.append` al final; test del `json.py` falso en el `site-packages` simulado (T40) |
| 3 — `.corepack` da falsos «no confiable» (important) | REQ-074: lista cerrada de extras (`.corepack` ≤ 4 KiB solo en la caché de corepack); fixtures y prueba en CI contra el `npm` del zip oficial de Node (T40) |
| 4 — instalador no detecta un CLI en marcha (important) | REQ-072: mutex `Local\Spacewise-<SID>-cli-running`; mecanismo declarado: `spacewise-cli.exe wait-idle --timeout 60 --kill-on-timeout` del propio binario firmado, llamado con `ExecWait` desde el gancho y el desinstalador, sin plugins de NSIS; T18 (subcomando y mutex) y T35 (gancho); fila de la tabla de amenazas actualizada |
| 5 — TOCTOU en los ficheros del paquete JS (minor) | decisión de la sesión: handles abiertos con `FILE_SHARE_READ` hasta que acaba el hijo (REQ-074, T40); REQ-055 lo cita como mitigación |
| 6 — configuración en carpetas antecesoras (minor) | decisión de la sesión: REQ-077 amplía la comprobación a `.npmrc`, `package.json` con `packageManager`, `pnpm-workspace.yaml`, `.yarnrc` y `.yarnrc.yml` hasta la raíz → «versión desconocida» con motivo; excepción declarada: el `.npmrc` de `%USERPROFILE%` (T40) |
| 7 — tamaño de la tabla de hashes (minor) | T41: hashes internados sin repetir, sin crates nuevos, y tope de 2 MiB que comprueba `build.rs` con test |
| 8 — `spacewise-cli` subsistema `windows` (minor) | decisión de la sesión: `start /wait` documentado en T36; la línea Request de REQ-024 marcada como sustituida en lo de `ng` |

## Plan review — ronda 4 (versión portable, REQ-079 y T42)

Revisión adversarial corta del 2026-12-02 sobre REQ-079 y T42; 8 hallazgos, todos aplicados:

| Hallazgo | Resolución |
| --- | --- |
| 1 — `data\` fuera del perfil hereda permisos de otros usuarios o no tiene ACL (bloqueante) | REQ-079: DACL protegida propia en cada arranque; otro dueño, ACE de escritura ajena o volumen sin `FILE_PERSISTENT_ACLS` → `DataDirUnavailable`; escritura probada con un fichero temporal; REQ-060 retocado; tests en T42 |
| 2 — DLL plantada junto al `.exe` portable se carga antes de `SetDefaultDllDirectories` | REQ-059: `/DEPENDENTLOADFLAG:0x800` y `/DELAYLOAD`; en portable no se añade la carpeta del `.exe`; T35 (enlazado y canario `version.dll`) y T42 |
| 3 — un CLI portable bloquea `wait-idle` del instalador | REQ-079: la portable no toma `cli-running`; test en T42 |
| 4 — «Borrar datos locales» de una portable sin `portable` borra `scheduled\` de la instalada | REQ-079: no toca `scheduled\`; ajustes de formato mayor en solo lectura; tests en T42 |
| 5 — detección instalada/portable debe fallar del lado seguro | REQ-079: igualdad exacta normalizada con `InstallLocation`; si no, portable; REQ-070 solo hacia `InstallLocation`; tests en T42 |
| 6 — búsqueda de escrituras en el registro y Procmon no prueban lo que dicen | Búsqueda ampliada (`RegSetKeyValue`, `winreg::`…) y Procmon filtrado por claves propias; las escrituras de Windows no cuentan |
| 7 — WebView2 sin verificación y carpetas por defecto de Tauri | test de `webview_check` con detector simulado; manual de `data\EBWebView` y ausencia de `%LOCALAPPDATA%\<identifier>\` y `%APPDATA%\<identifier>\` |
| 8 — choque de T42 con T37 y cesiones sin anotar | T37 depende de T42; «Paralelismo» y cesiones actualizados; excepción del `mod` en `crates/cleaner/src/lib.rs` anotada |

## Decisiones del usuario del 2026-12-02 (tarde)

| Tema | Decisión | Tareas |
|---|---|---|
| Umbral de agrupación «otros» del gráfico | Relativo al disco: agrupa lo que pesa menos del 1 % de la capacidad, con un mínimo de 64 MiB; configurable en `PruneConfig`. Sustituye al 64 MiB fijo del spec y al 1,5 GB de `design/dataviz.md` | T28 (actualizar spec y `design/dataviz.md`) |
| Carpeta del instalador | Fija en `%LOCALAPPDATA%\Programs\Spacewise`, sin página para elegirla (las tareas programadas exigen una carpeta cerrada a otras cuentas, T23 C1) | T35 |
| Repositorio remoto | Crear ya el repo en GitHub, **privado**, subir la rama y que corra la CI; la clave del updater como secreto cifrado del repo. Publicarlo cuando el usuario lo decida | siguiente sesión |
| Verificación del zip de Node en CI | Añadir la comprobación de la firma GPG de `SHASUMS256.txt.sig`, con las claves públicas de los publicadores de Node fijadas en el repo | T40 |
| Aviso de raíces de nube ilegibles (T19 H12) | Al log de diagnóstico rotado, sin aviso en la UI | T13, T21 |
| «Borrar datos locales» con tareas activas | Borra también las tareas del Programador del usuario (`\Spacewise\<SID>\`), avisándolo en el mismo diálogo de confirmación | T21, T22, T33 |
| «Qué se pierde» en las reglas (noche del 2026-12-02) | Cada regla del seed lleva `loss_es` y `loss_en` (una frase: qué pierde el usuario al limpiar); la UI los muestra desde `CandidateDto.loss_es/loss_en`. En las reglas informativas dicen que Spacewise no borra nada. Los textos los revisa el usuario | T11, T20, T29 |
| Botón «Abrir Configuración» con lista cerrada (noche del 2026-12-02) | Campo opcional `settings_uri` en la regla (`ms-settings:` + `[a-z0-9-]`, validado al cargar). El comando `open_settings(candidate_id)` lee la URI de la regla en el backend y la abre con `ShellExecuteW`; el frontend nunca manda la cadena; `CandidateDto.has_settings_action` dice si mostrar el botón. Modelo de amenazas F1-14 | T11, T20, T29 |
| Repositorio público (noche del 2026-12-02) | El repo se hace **público antes del primer tag v0.1.0**; el endpoint del updater y `SECURITY.md` quedan sin cambios | T40 |
| Idioma en el backend (noche del 2026-12-02) | El idioma (`es` o `en`) se guarda en los ajustes del backend (`Settings.language`), compartido por la app y el CLI (textos de los avisos de la tarea programada) | T21, T22, T32 |
| Último resultado y próxima ejecución (noche del 2026-12-02) | El último resultado de la tarea programada se marca como visto en el backend (`mark_scheduled_result_seen`) y la próxima ejecución se lee del Programador (`NextRunTime`, campo `next_run`) | T22, T33 |
| Barra de título propia (noche del 2026-12-02) | La app usa la barra de título propia de la maqueta, con botones de ventana; la hace la UI | T37 |
| Patrones para daltonismo (noche del 2026-12-02) | Un interruptor en Ajustes, apagado por defecto | T32 |
| Certificado de firma de prueba (noche del 2026-12-02) | Certificado autofirmado en `CurrentUserMy`, que se borra al acabar T39 | T35, T39 |
| Prueba con dos cuentas de Windows (noche del 2026-12-02) | En T39 se salta; queda cubierta por los tests automáticos | T39 |

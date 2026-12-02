# Revisión adversarial del plan — ronda 1 (2026-12-02)

Veredicto: **revise**. Hay que corregir B1-B6 e I7, I9, I10, I11 e I14 antes de aprobar; el resto también se incorpora.

## Bloqueantes
- **B1 — Por el IPC la UI puede colar rutas o el borrado definitivo** (T13, T14; REQ-026, REQ-050). `run_cleanup` recibe solo el id de un plan guardado en el backend más los ids de los candidatos, nunca rutas ni flags. El motor busca la regla por id en el seed incrustado para decidir `PermanentDelete`. Test: IPC con una ruta fuera del plan, o `permanent:true` en una regla `revisar`, devuelve `Rejected`. Las capabilities de Tauri solo llevan comandos propios, sin plugins fs ni shell.
- **B2 — Una variable vacía o un marcador mal puesto ensancha la raíz de la regla** (T9, T10; REQ-020, REQ-031). Al resolver se exige ruta absoluta con profundidad mínima, que no sea raíz de unidad ni perfil, y que no sea antecesora de una ruta protegida; lo que venga de Ajustes se valida igual. Hay que definir la semántica de `*` y `{a,b}` en los patrones. Tests con entorno vacío y con el marcador `C:\`.
- **B3 — La Papelera puede borrar para siempre en silencio** (T11; REQ-028). Con `FOFX_RECYCLEONDELETE`, un elemento mayor que la cuota de la Papelera se borra definitivamente. Usar `FOF_WANTNUKEWARNING` o un `IFileOperationProgressSink` que cancele ese elemento. Test con un elemento mayor que la cuota de un volumen de prueba (VHD).
- **B4 — El comando del seed es texto libre** (T8, T12; REQ-024). Pasar a campos estructurados `program` + `argv: []` (o una tabla compilada `id → argv`); el texto libre queda solo como guía. Revalidar el recuento 47/30/17.
- **B5 — Los tests fuera de `crates/cleaner` pueden tocar rutas reales** (T13, T14). El entorno y la raíz se inyectan en el motor, y una guarda de sandbox (feature de test) entra en pánico si se sale del `TempDir`; se aplica también en src-tauri y bench-cli. Vaciar la Papelera va detrás de un trait, con un doble en los tests.
- **B6 — El repo público filtraría datos personales** (T29; REQ-051). `docs/research/disk-inventory.md` trae el nombre de usuario y rutas reales. Hay que decidirlo en T1, antes del primer commit. T7 saca las rutas del entorno, nunca de literales.

## Importantes
- **I7 — TOCTOU** (T11; REQ-031). Comparar `(VolumeSerial, FileId)` con lo guardado en la vista previa. El borrado definitivo se hace sobre el mismo handle (`FileDispositionInfoEx` POSIX) o con `remove_dir_all`. La lista protegida se normaliza igual que la salida de `GetFinalPathNameByHandleW` (`\\?\`, nombres largos 8.3, mayúsculas con la tabla de NTFS, puntos y espacios finales, ADS `:`). Se exige el mismo volumen que la raíz de la regla, para cubrir las unidades montadas en carpeta.
- **I8 — Reparse points y nube** (T4, T5; REQ-003, REQ-010, REQ-033). Se decide por etiqueta (`IsReparseTagNameSurrogate`, `CLOUD_*`, `APPEXECLINK`). No se entra en carpetas con `RECALL_ON_OPEN`. No se recicla una carpeta con descendientes de nube, y se protegen las raíces de `SyncRootManager`.
- **I9 — REQ-021: `FILE_ID_EXTD_DIR_INFO` no trae el número de enlaces** (T5, T10). Se abre con `FILE_READ_ATTRIBUTES|OPEN_REPARSE_POINT` solo en los candidatos, saltando la nube. La atribución de hardlinks es determinista. Test con un enlace fuera de la raíz escaneada.
- **I10 — `npm`, `pnpm`, `yarn` y `ng` son `.cmd`** (T12; REQ-024). Búsqueda propia en `PATH`, solo con directorios absolutos y solo `.exe`. Para los `.cmd`, decisión explícita y la spec ajustada.
- **I11 — El rendimiento se mide tarde** (T16; REQ-040 a 043). Se mide en el C: real, solo lectura, después de T6 y antes de la UI, con umbral de seguir o parar. Fallback sin admin: `NtQueryDirectoryFile` con buffer grande y ajuste de hilos; si no llega, se renegocia con el usuario (adelantar la MFT exige admin y choca con REQ-036). La arena y los índices `u32` van en T6. Corregir la referencia «T29» → T30.
- **I12 — WebView2 abre conexiones propias** (REQ-048). Cortarlas con `additionalBrowserArgs` y medir con netstat por proceso en T30.
- **I13 — Falta la UI de progreso y cancelación** (REQ-005) y no hay cómo lanzar la «acción oficial» de REQ-022. Añadirlo a T21 o T23.
- **I14 — Orden de tareas.** La clave del updater se genera en T15. T11 depende de T8 y T10. Hay una revisión de seguridad del limpiador justo después de T13.
- **I15 — Tareas demasiado grandes.** Partir T11 (revalidación y decisión / Papelera y borrado) y T14 (IPC y estado / ajustes, log e instancia única). Crear un crate `testkit` compartido con la fábrica de junctions, hardlinks y sparse.

## Menores
- **M16** — plan:44 dice «T16» donde debe decir T17.
- **M17** — La puerta de diseño se hace comprobable con una marca de aprobación (fichero o línea con fecha) que T18-T20 comprueban. T30 reconstruye el instalador después de T28 y T29.
- **M18** — T1 declara de antemano los módulos de `lib.rs` para que las tareas paralelas no choquen.
- **M19** — Añadir `@playwright/test`, `@axe-core/playwright` y el paso `playwright install`. `allowBuilds` explícito `{}` (esbuild sin scripts, comprobado con `vite build`). Añadir `cargo-deny` o `cargo-audit`.
- **M20** — Los 200 ms se miden en Playwright, no en jsdom. REQ-019 se valida en `build.rs`. Alinear `compact` con la FSCTL en REQ-009. Plan B si el `AllocationSize` no cuadra en los comprimidos. Restaurar desde la Papelera usando el registro.

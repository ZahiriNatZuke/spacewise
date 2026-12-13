# Specification: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Summary

Lo que el usuario marca se limpia, o la app dice por qué no antes de empezar y al terminar. Lo ya limpiado no reaparece.

## Requirements

- **REQ-001** — Un fichero de configuración solo bloquea las herramientas que lo leen: `.npmrc` y `package.json` con
  `packageManager` a npm, pnpm y yarn; `pnpm-workspace.yaml` a pnpm; `.yarnrc` y `.yarnrc.yml` a yarn; `global.json` a
  dotnet. uv y pip no se bloquean por ninguno de ellos. El `.npmrc` de `%USERPROFILE%` sigue exento. Sustituye a la
  lista única de REQ-077 de `spacewise-mvp`.
  - Request: "arreglar el bloqueo por .yarnrc sin perder la protección"
  - Verify: test `crates/cleaner/tests/child_env.rs`
- **REQ-002** — El `.yarnrc` de `%USERPROFILE%` no bloquea a yarn si cabe en 64 KiB, se puede leer y solo tiene
  líneas vacías, comentarios y `lastUpdateCheck <número>` (lista cerrada tras la revisión de seguridad). En cualquier otra carpeta sigue bloqueando.
  - Request: "arreglar el bloqueo por .yarnrc sin perder la protección"
  - Verify: test `crates/cleaner/tests/child_env.rs`
- **REQ-003** — La revisión muestra como no ejecutable, con su motivo traducido, una limpieza que se bloquearía al
  ejecutar, no la cuenta en el total y la comprobación se repite al ejecutar.
  - Request: "avisar de los bloqueos antes de limpiar"
  - Verify: test `src-tauri/src/ipc/tests/clean.rs` y `src/features/cleanup`
- **REQ-004** — En el resultado, toda limpieza no ejecutada sale aparte, la primera, como «No se limpió» con un motivo
  traducido; «Otro resultado» no se usa para ningún resultado conocido. Lo liberado en parte dice cuántos elementos quedaron.
  - Request: "dar siempre el motivo"
  - Verify: test `src/features/cleanup`
- **REQ-005** — Lo limpiado después de un análisis no se vuelve a ofrecer al cambiar de disco, al cargar su escaneo
  guardado ni al reabrir la app, y se avisa de cuánto se limpió; un análisis nuevo lo reinicia. Cuenta como limpiado lo
  borrado, lo enviado a la Papelera, lo que hizo una herramienta que terminó con código 0 y lo que se quitó en su mayor
  parte (más elementos quitados que fallidos). Una regla hecha con administrador cuenta entera. En un disco extraíble
  solo vale lo limpiado desde que se abrió la app, porque su letra puede pasar a otro.
  - Request: "recordar lo limpiado por disco"
  - Verify: test `src-tauri/src/ipc/tests` y `src/app`
- **REQ-006** — Tras borrar en el análisis vivo, la barra descuenta lo borrado de su categoría. Su longitud nunca pasa de la capacidad,
  tampoco al vaciar la Papelera o tras limpiar una herramienta.
  - Request: derived: el usuario vio los datos de antes de limpiar junto al espacio libre de ahora
  - Verify: test `src/features/summary`
- **REQ-007** — Mientras se abre un escaneo guardado, desde el Resumen o Explorar, se ve un indicador de carga con texto.
  - Request: "añadir el indicador de carga"
  - Verify: test `src/features/summary` y `src/app`
- **REQ-008** — `node_modules`, `.venv`, `dist`, `target` y `.next` de proyectos tienen riesgo «Revisar», no se
  preseleccionan y dicen que el proyecto no funciona hasta reinstalar.
  - Request: "sacar los proyectos de «Seguro»"
  - Verify: test `crates/rules`
- **REQ-010** — La unidad virtual de Google Drive no sale entre los discos. Sustituye esa parte de REQ-087 de
  `spacewise-0.3`; la caché de `DriveFS` de 1 GiB o más sigue saliendo en la unidad que la guarda.
  - Request: "pero entonces esa mierda no aporta ninguna informacion, para que carajo esta entonces?" (2026-12-13)
  - Verify: test `src/features/summary/feedback.test.tsx`
- **REQ-011** — Los anillos de Explorar se dibujan a su tamaño real, sin ampliar bordes ni letras; las líneas entre
  piezas miden 1 px en las dos vistas y el foco sigue la forma de la pieza. El rediseño queda para la 0.4.
  - Request: "es que todos los bordes o elementos similares son excesivamente gruesos" (2026-12-13)
  - Verify: manual, capturas de la app real
- **REQ-012** — Al limpiar un almacén de pnpm se limpia ese almacén: con `--store-dir` y con el pnpm que lee su formato
  (el activo u otro que tenga corepack). Si no hay ninguno, la revisión dice cuál falta. No se lanza si el almacén, o una
  carpeta suya que pnpm vacía, es un enlace.
  - Request: "caché de pnpm igual tras limpiar D:" (punto 2 del mensaje inicial; visto al probar la app real)
  - Verify: test `pnpm_store`, `each_pnpm_store_is_pruned_by_the_pnpm_that_reads_it`; manual, limpieza real de D:
- **REQ-009** — La versión 0.3.1 queda publicada y sus sumas y firmas comprobadas tras la descarga anónima.
  - Request: "Sacar la 0.3.1"
  - Verify: cmd comprobación de la release

## Acceptance scenarios

### Scenario: `.yarnrc` que Yarn crea solo

- **Given** un `.yarnrc` en el perfil con solo `lastUpdateCheck`
- **When** el usuario limpia las cachés de npm, pnpm, uv y yarn
- **Then** las cuatro herramientas se ejecutan

### Scenario: volver al disco limpiado

- **Given** D: limpiado y después C: analizado
- **When** el usuario vuelve a D: y abre su escaneo guardado
- **Then** lo limpiado no aparece y se lee cuánto se limpió

## Edge cases and failure behavior

- Registro de operaciones ilegible o borrado: no se oculta nada y se sigue igual que antes.
- Simulaciones, omitidos, fallidos y bloqueados no cuentan como limpiados.
- La misma ruta limpiada dos veces cuenta una sola vez.

## Non-functional requirements

- Seguridad: la vista previa nunca lanza nada; el bloqueo se decide siempre al ejecutar. Sin conexiones nuevas.
- Accesibilidad: el indicador de carga es `role="status"`; los motivos no dependen del color.

## Non-goals

- Rediseño del flujo de limpieza (0.4).

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

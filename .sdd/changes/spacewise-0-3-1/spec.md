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
- **REQ-002** — El `.yarnrc` de `%USERPROFILE%` no bloquea a yarn salvo que, en una línea que no empiece por `#`, contenga `yarn-path`,
  `cache-folder`, `--` o un escape Unicode, mida más de 64 KiB o no se pueda leer. En cualquier otra carpeta sigue bloqueando.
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

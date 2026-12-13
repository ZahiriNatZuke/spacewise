# Research: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Current behavior

- `check_ancestors` (`crates/cleaner/src/child_env.rs`) mira `.npmrc`, `pnpm-workspace.yaml`, `.yarnrc`, `.yarnrc.yml` y
  `package.json` con `packageManager` para **todas** las herramientas; solo exceptúa el `.npmrc` del perfil.
- Solo se llama desde `Runner::run_inner`, nunca desde `Runner::preview` (`crates/cleaner/src/command.rs`).
- Registro de operaciones real (2026-12-03 a 2026-12-13): el 100 % de los comandos acabó en `command_not_run:blocked`.
- `ChildEnv` ya fija `YARN_IGNORE_PATH=1`, que anula `yarn-path`.
- `resultKind` (`src/features/cleanup/cleanup-model.ts`) manda `command_not_run` a «Otro resultado» sin motivo.
- El reductor `drive` (`src/app/state.tsx`) pone `cleaned: null`; `scan-done` de otra unidad y `saved-loaded` también.
- `SummaryScreen.explore` solo deshabilita el botón; `Shell.exploreSaved` no muestra nada.
- La barra suma categorías del escaneo y el espacio libre de ahora: tras borrar, pasa de la capacidad del disco.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `crates/cleaner` | Lanzar herramientas | Bloqueo por herramienta, visible en la vista previa | `child_env.rs`, `command.rs` |
| `src-tauri/src/ipc` | DTO | Campos nuevos y comando `get_cleaned_since` | `clean.rs`, `saved.rs` |
| `docs/rules` | Semillas | Riesgo de `node-modules-projects` | `disk-rules-seed.json` |
| `src` | UI | Revisión, resultado, Resumen, Explorar | `ReviewScreen.tsx`, `ResultsPanel.tsx`, `state.tsx` |

## Existing conventions

- Motivos como códigos en `verify/reason.rs`, con el mismo texto en `src/i18n`; contratos en `src/ipc/__contract__`.

## Dependencies and integrations

- Ninguna dependencia nueva. Yarn 1 lee `.yarnrc` y acepta en él argumentos (`--comando.opcion valor`).

## Risks and unknowns

- El tamaño que libera una herramienta es una estimación; la barra solo descuenta lo borrado por la app.

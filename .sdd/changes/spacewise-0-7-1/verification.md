# Verification: Spacewise 0.7.1: texto de la interfaz sin selección, salvo lo que se copia

## Environment

- Revision: rama fix/ui-text-selection sobre 7e2537e (cambios sin commit al verificar)
- Relevant runtime and tool versions: Node 24, pnpm 11.17.0, Playwright 1.65.1 (Chromium), WebView2 de Windows 11 para la app compilada

## Evidence

<!-- One row per requirement. Result is pass, fail or skip; skip needs evidence explaining why. -->

| Requirement | Check performed | Result | Evidence |
| --- | --- | --- | --- |
| REQ-001 | Estilo calculado y arrastre sobre títulos y barra lateral | pass | `e2e/selection.spec.ts` (7 vistas, limpieza, confirmar, ayuda); app compilada con `e2e/installed/v071.mjs`: cuerpo `none default`, arrastrar sobre título y barra no marca nada |
| REQ-002 | Campos de texto quedan fuera de la lista negra | pass | `e2e/selection.spec.ts` acepta input/textarea y no encontró otros elementos seleccionables |
| REQ-003 | Lista cerrada de lo seleccionable | pass | `e2e/selection.spec.ts` falla con cualquier elemento seleccionable fuera de la lista (encontró las `option` y se corrigió); app compilada: versión y ruta del mapa `text text`, versión se marca al arrastrar |
| REQ-004 | Ruta dentro de una casilla | pass | `e2e/selection.spec.ts`: `.clean-paths label .untrusted` da `none default` |
| REQ-005 | «Copiar ruta» copia y avisa | pass | `Explorer.test.tsx` (copia y fallo); app compilada: copia la ruta mostrada y dice «Copiado» (portapapeles interceptado en la página para no pisar el del usuario) |
| REQ-006 | Versión y documentación | pass | 0.7.1 en Cargo.toml, Cargo.lock, package.json, tauri.conf.json, README; CHANGELOG y guía en 5 idiomas; `pnpm check:scripts` verde |

## Commands

<!-- One row per command declared in .sdd/project.json (test, lint, typecheck, build, format, ...).
Without a declaration, list what was run. Never invent a command. -->

| Command | Run | Result | Evidence |
| --- | --- | --- | --- |
| test | cargo test --workspace && pnpm vitest run --maxWorkers=2 && pnpm test:reports | pass | cargo 68 suites ok; vitest 831/831; reports exit 0 |
| e2e | pnpm playwright test --workers=1 | pass | 86/86 en 8,8 min |
| lint | cargo clippy -D warnings && eslint | pass | exit 0 en ambos |
| format | cargo fmt --check && prettier --check | pass | exit 0 |
| typecheck | pnpm tsc -b --noEmit | pass | exit 0 |
| supply-chain | check-exact-versions, check-i18n-keys, check-personal-paths, cargo deny | pass | dentro de check:scripts; cargo deny: advisories, bans, licenses, sources ok |
| build | cargo build --workspace && pnpm vite build | pass | cubierto por `pnpm tauri build` (compila el workspace en release y hace el build de Vite) |
| package | pnpm tauri build | pass (sin firma del updater) | exe e instalador 0.7.1 generados; la firma del updater falla en local por no tener la clave, que solo está en el entorno `release` de la CI |

## Quality checks

- [x] Project-native tests pass.
- [x] Lint, formatting, type checking, and build checks pass where applicable.
- [x] Secret scanning passes. (gitleaks sobre el diff y los ficheros nuevos)
- [x] No unrelated changes are present.

## Release

- `v0.7.1` publicada el 2026-12-21 (PR #38, merge 288fae5; flujo release en verde).
- `SHA256SUMS` cuadra con los seis ficheros; `verify-signature.mjs` valida el instalador y el zip portable con la clave del updater y rechaza un instalador alterado.
- `latest.json` anuncia 0.7.1 con la URL del instalador de la etiqueta.
- Authenticode: instalador y los tres exe del zip sin firmar, igual que en 0.7.0 (todavía no hay certificado); la paridad se mantiene.

## Deviations and residual risk

- En la app compilada la copia se intercepta en la página: no se comprobó la escritura en el portapapeles de Windows, que usa la misma vía que «Copiar» de los comandos desde 0.4.1.
- Las rutas de duplicados y de las casillas de Limpieza no se seleccionan (REQ-004): para copiarlas está la revisión o el mapa.

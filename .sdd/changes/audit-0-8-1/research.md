# Research: Full review of 0.8.1 (interface, behaviour, performance, security, accessibility) and fixes for a new release

## Current behavior

Base: `main` en `11edd2c` (0.8.1, CI y recorrido sobre la app real en verde el 2026-12-22). Nueve revisores de solo
lectura leyeron el código por partes el 2026-12-23; cada entrega cita fichero y línea y está en `findings/`:

| Parte | Entrega | Hallazgos |
| --- | --- | --- |
| Qué se borra y reglas | `findings/delete.md` | 3 altos, 6 medios |
| Herramientas externas | `findings/tools.md` | 1 medio, 3 bajos |
| Frontera de privilegios | `findings/elevated.md` | 2 medios, 3 bajos |
| App Tauri y comandos | `findings/ipc.md` | 1 alto, 3 medios, 2 bajos |
| Red y publicación | `findings/network-release.md` | 4 medios, 3 bajos |
| Motor de análisis | `findings/scanner.md` | 2 medios, 2 bajos |
| Lógica de la interfaz | `findings/ui-logic.md` | 3 medios, 7 bajos |
| Accesibilidad e interfaz | `findings/ui-a11y.md` | 5 medios, 5 bajos |
| Textos y documentos | `findings/texts-docs.md` | 5 medios, 4 bajos |

Los cuatro altos se releyeron en la sesión principal y se confirman: `crates/rules/src/exclusions.rs:866-878` y
`src-tauri/src/ipc/clean.rs:636-655` (la exclusión interior no frena la herramienta), `crates/cleaner/src/manual.rs:494-509`
(la copia conservada solo por identidad), `docs/rules/disk-rules-seed.json:302-318` sin ningún filtro de fecha en
`candidates.rs`, `walk_delete.rs` ni `recycle.rs`, y `src-tauri/src/settings.rs:220-263` (un marcador ausente da los
valores por defecto de todo el fichero).

Medición sobre la portable publicada de la 0.8.1 (`e2e/installed/audit.mjs`, escritorio oculto, disco D:, con la CPU
al 95 % por otras sesiones; el informe completo queda fuera del repo porque lleva nombres de discos): interfaz cargada en 187 ms y ventana usable a
los 2,0 s; análisis de D: en 3,4 s sin tareas largas (peor hueco entre fotogramas, 120 ms); 445 MiB en reposo y 715
tras analizar; 0 fallos de axe y 0 controles sin nombre en las 7 pantallas en claro y oscuro; ningún texto cortado ni
desbordado en los cinco idiomas; consola sin errores. Único dato nuevo: los botones con aspecto de enlace que van
solos («Leer la licencia», «Ver como tabla») miden 10 px de alto (`src/features/summary/summary.css:647-657`).

Comprobado en esta PC para DELETE-7: `%LOCALAPPDATA%\JetBrains\WebStorm2026.2` contiene `LocalHistory`, `plugins` y
`fileHistory` además de `caches`, `index`, `log`, `tmp` y `jcef_cache`; no hay Teams ni VS Code instalados.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `crates/rules`, `docs/rules/disk-rules-seed.json` | Reglas, zonas protegidas, exclusiones | Límite de 24 h en temporales, Steam por manifiesto, tres reglas recortadas, carpetas conocidas movidas | `findings/delete.md` |
| `crates/cleaner` | Borrado, duplicados, desatendido, herramientas | Copia conservada, freno, nube, vista previa, pnpm, parada | `findings/delete.md`, `findings/tools.md` |
| `crates/scanner`, `crates/diaglog` | Análisis, guardado, registro | Tope de bloque, `never_enter` en USN, rotación, clústeres de 2 MiB | `findings/scanner.md` |
| `crates/cli`, `crates/scheduler` | Tareas programadas | Tareas ajenas, resultados de fallo e interrupción | `findings/elevated.md` |
| `src-tauri/src` | Comandos, ajustes, ventana, actualización | Marcadores, cierre con limpieza, comandos `async`, firma del instalador, descarga visible | `findings/ipc.md`, `findings/network-release.md` |
| `src-tauri/nsis`, `scripts/`, `services/reports` | Instalador, comprobaciones, Worker | Borrado de datos al desinstalar, comprobaciones más estrictas, título genérico | `findings/network-release.md` |
| `src/` | Interfaz | Carreras de Limpieza, tareas, foco, diálogos, regiones vivas, contraste | `findings/ui-logic.md`, `findings/ui-a11y.md` |
| `docs/`, `README*`, catálogos | Documentos y textos | Afirmaciones falsas corregidas en los cinco idiomas | `findings/texts-docs.md` |

## Existing conventions

- Código y mensajes del programa en inglés; textos de la interfaz en `src/i18n/{es,en,pt,fr,it}.json` y los del motor en
  `crates/cleaner/src/texts/`, con paridad comprobada por `scripts/check-i18n-keys.mjs`.
- Clippy sin `unwrap` ni `expect`; `unsafe` solo en `ffi`; versiones exactas; colores solo por tokens.
- Lo destructivo o persistente se confirma con `native_confirm`; la WebView manda identificadores, no rutas.
- Comandos pesados de uno en uno con `turnstile.sh`; la app de prueba, en el escritorio oculto y con el fichero `portable`.

## Dependencies and integrations

- Sin dependencias nuevas. `tauri-plugin-updater` 2.14.1 ya permite `configure_client` para los topes de la descarga.
- El Worker `spacewise-reports` se despliega aparte; el código cambia aquí y el despliegue lo confirma el dueño.

## Risks and unknowns

- TOOLS-1 tiene confianza media: falta ver en una instalación real que `pnpm.exe` 11 carga `dist/pnpm.mjs`. Se
  implementa igual porque solo añade comprobaciones.
- DELETE-7: sin Teams ni VS Code en esta PC; se recorta hacia borrar menos con lo que se sabe de esos programas.
- El desinstalador con borrado de datos no se puede ejecutar en esta PC (borraría los datos reales del dueño).
- Dudas sin confirmar que quedan para el dueño: el reanálisis rápido como administrador podría poner a 0
  `System Volume Information` (`findings/scanner.md`), y los anuncios de `role="status"` con Narrador.

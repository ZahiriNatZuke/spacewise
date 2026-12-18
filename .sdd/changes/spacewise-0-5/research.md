# Research: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Current behavior

- **NuGet.** El registro de operaciones muestra `exit_code=Some(1)` y `disk_freed=0`. Reproducido con las cachés desviadas:
  sin `ProgramFiles`, `Value cannot be null. (Parameter 'path1')`; con ella, código 0 y caché borrada.
- **Análisis como administrador.** `useElevatedScan` (`src/features/summary/ScanMenu.tsx`) dice si el disco lo admite, no cómo
  se hizo el último. El backend lo sabe (`src-tauri/src/ipc/scan.rs`, variable `elevated`) y no lo envía.
- **Duplicados.** Solo se llega desde Explorar (`Shell.tsx`, `dupesFor`). Cada grupo se titula con el número de copias y el tamaño.
- **Limpieza en curso.** `RunningScreen.tsx` conserva en `RunTerminal` la salida de herramientas ya terminadas. Hay reloj del
  paso, no del total.
- **Historial.** `UsageHistory.tsx` pinta los cambios sin color. `.runs-columns button` no tiene relleno propio.
- **Errores graves.** No hay `panic::set_hook`: un pánico en un comando lo atrapa `ipc/guard.rs`; fuera de ahí no deja informe.
  `crates/diaglog` quita usuario, equipo y secretos, pero conserva el resto de cada ruta.
- **Red.** Solo el actualizador. `shell_open.rs` abre direcciones de una lista cerrada.

## Impact map

| Area | Current responsibility | Expected impact | Evidence |
| --- | --- | --- | --- |
| `crates/cleaner` | Entorno de las herramientas | Carpetas de programas solo para `dotnet` | `child_env.rs` |
| `src-tauri/src/settings.rs` | Ajustes, formato 5 | Formato 6: acento e informes de error | `CURRENT_VERSION` |
| `src-tauri` | Comandos, red y apertura de enlaces | Informe de error, envío, enlaces de GitHub | `main.rs`, `shell_open.rs` |
| `src/app`, `src/features` | Pantallas | Barra lateral, Duplicados, Historial, limpieza, Ajustes, Acerca de | Arriba |
| Cloudflare Worker | No existe | Recibe informes y crea issues | Cuenta comprobada el 2026-12-17 |
| Documentación | Promete una sola conexión y ningún informe | Cambia en la misma versión | `docs/privacy.*`, README, `SECURITY.*` |

## Existing conventions

- La interfaz manda identificadores, nunca rutas ni direcciones. Colores y medidas solo desde `tokens.css`.
- Textos en español e inglés; `scripts/check-i18n-keys.mjs` lo comprueba.

## Dependencies and integrations

- `reqwest` ya está en el árbol por el actualizador: pasaría a ser dependencia directa, misma versión.
- Cloudflare: Worker y Durable Object con SQLite, ambos en el plan gratuito. GitHub: API de issues.

## Risks and unknowns

- Confirmado: un token dentro de la app se puede extraer. Los issues del repo son públicos.
- Confirmado: el límite por petición del Worker es aproximado; el tope diario exacto necesita el Durable Object.
- Por comprobar: que WebView2 dé el color de Windows; si no, se lee del registro.

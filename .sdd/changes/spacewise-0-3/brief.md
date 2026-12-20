# Brief: Spacewise 0.3.0: último escaneo completo, nube, modo experto, fase 2 y fase 3

## Problem

La 0.2.x solo conserva el resultado del último escaneo mientras la app está abierta (REQ-080), y lo que se
guarda entre sesiones es un mapa de carpetas recortado (8 niveles, 5000 carpetas) en el almacenamiento del
WebView. Al abrir la app no se puede explorar de verdad el último análisis de cada disco. Además, la app no
sugiere liberar espacio de la nube, no deja limpiar nada protegido aunque sean datos del propio usuario, y
todo lo de la fase 2 (ayudante elevado, MFT/USN, reglas con admin) y la fase 3 (duplicados, deshidratar
OneDrive, crecimiento entre escaneos, exclusiones, USB, red, portable con tareas y actualización) sigue fuera.

## Desired outcome

Una 0.3.0 que, al abrirla, muestra el resumen y la exploración completa del último escaneo de cada disco;
que pide volver a analizar antes de limpiar; que sugiere liberar espacio de la nube sin perder datos; que
ofrece un modo experto opcional para limpiar datos del usuario bloqueados por defecto (nunca el sistema); y que
cierra la fase 2 y la fase 3 del MVP. Todo con el flujo SDD y la misma vara de seguridad del MVP.

## In scope

- Correcciones de la 0.2.1 (ya fusionadas en `main` en 7b662ba): notas de actualización legibles, un solo
  diálogo de actualización, título del último escaneo, botón «Volver a analizar», categorías del desglose.
- Último escaneo completo guardado por disco y explorable al arrancar; limpiar exige un escaneo nuevo.
- Historial como resumen por escaneo y crecimiento entre escaneos.
- Nube: uso local frente a solo en línea, liberar espacio de OneDrive (deshidratar) y guía para Google Drive.
- Modo experto opcional para el nivel «datos del usuario» de las zonas protegidas.
- Fase 2: ayudante elevado bajo demanda, escaneo por MFT y rescaneo por USN, las 16 reglas con `requires_admin`.
- Fase 3: duplicados por hash, exclusiones con patrones, limpieza en USB, escaneo de unidades de red, tareas
  programadas y actualización automática en la versión portable.

## Out of scope

- Firma de producción de pago (decisión del usuario del 2026-12-12: «eso sí será lo único que quedará aparte»).
  No se prepara nada nuevo para ella.
- Todo lo de la lista «Nunca» del MVP sigue fuera (ver `spec.md`, «Non-goals»).

## Constraints and risks

- Comandos pesados de uno en uno con `bash ~/.claude/scripts/pesado.sh <comando>` en la PC; `vitest` con
  `--maxWorkers=2`.
- La nube de desarrollo es Linux: los crates de Rust solo se compilan para `x86_64-pc-windows-msvc`
  (`cargo check`/`clippy` sí, `cargo test` no). Todo lo que necesite Windows real, UAC, OneDrive, USB o red se
  hace y se prueba en la PC del usuario.
- Sin dependencias nuevas si Windows ya trae la API (compresión con la Compression API, hash con CNG).
- El ayudante elevado sin firma muestra UAC de «editor desconocido»: aceptado, porque la firma queda fuera.
- Un escaneo de C: tiene unos 7 millones de entradas; el fichero guardado tiene que caber en disco y cargarse
  dentro del límite de memoria de REQ-041.

## Log

- 2026-12-19: la carpeta pasa de `spacewise-0.3` a `spacewise-0-3` (el nombre con punto no lo admite la herramienta; solo cambia el nombre). La 0.3.0 se publicó el 2026-12-12 (hora de Uruguay) con el flujo de publicación en verde (run 49047133565) y siete ficheros; las casillas del plan no se llevaron al día durante el trabajo y se dejan como están. Se cierra el registro.

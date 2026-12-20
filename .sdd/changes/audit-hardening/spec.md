# Specification: Close the findings of the 0.5.3 audit (security, robustness, usability)

## Summary

La app cierra los hallazgos de la revisión de la 0.5.3: la clave del actualizador se usa en un job limpio, lo que pide
administrador solo se ofrece desde una carpeta cerrada a otras cuentas, la portable renueva sus tres ejecutables, los
ajustes sobreviven a un corte de luz, los fallos de disco se explican, y quien abre la app por primera vez recibe una
bienvenida y tiene ayuda a mano. No cambia de versión ni se publica.

## Requirements

- **REQ-001** — La clave privada del actualizador solo está en un job de `release.yml` que no clona el repositorio, no
  instala dependencias y no compila: baja los artefactos y firma con un firmador fijado por SHA-256.
  `check-signing-key.mjs` falla si ese job gana un `checkout`, un `pnpm`, un `cargo` o un `npx`.
  - Request: «todos los ajustes que detectaste que necesita la revisión de rendimiento, seguridad, usabilidad»
  - Verify: test `scripts/check-signing-key.test.mjs`
- **REQ-002** — El ayudante elevado solo se lanza si `spacewise-helper.exe` y su carpeta están en un volumen con ACL y no
  admiten escritura de nadie más que el usuario, SYSTEM y Administradores. Si no, la app no ofrece lo que pide
  administrador y dice por qué. Cuando la carpeta de la portable está cerrada, una `update\` abierta a otras cuentas se
  descarta sin aplicarse; en una carpeta abierta (por ejemplo exFAT) la actualización portable sigue como hoy.
  - Request: derived: hallazgo 3 de seguridad de la revisión
  - Verify: test `crates/helper`, `src-tauri/src/portable_update.rs`
- **REQ-003** — La actualización portable renueva `Spacewise.exe`, `spacewise-cli.exe` y `spacewise-helper.exe`, y si
  falla a medias deja los tres como estaban. Vale para las actualizaciones que aplica ya esta versión: el primer salto
  desde una 0.5.x lo aplica el programa viejo y conserva su ayudante, que sigue sirviendo porque el protocolo no cambia.
  - Request: derived: hallazgo 4 de seguridad de la revisión
  - Verify: test `src-tauri/src/portable_update.rs`
- **REQ-004** — Todo guardado de una limpieza programada en modo limpiar (crearla o cambiarla, aunque las reglas sean
  las mismas) pide una confirmación en una ventana nativa de Windows; al cancelar no se guarda ni se registra nada. En
  modo informe no hay ventana.
  - Request: derived: hallazgo 5 de seguridad de la revisión
  - Verify: test `src-tauri/src/scheduled_ipc.rs`
- **REQ-005** — `set_settings` no añade ni cambia rutas de marcadores: solo conserva las guardadas o quita alguna. Una
  ruta nueva entra únicamente por el selector nativo de carpetas.
  - Request: derived: hallazgo 6 de seguridad de la revisión
  - Verify: test `src-tauri/src/ipc/app.rs`
- **REQ-006** — Un flujo semanal programado corre la auditoría de crates y de paquetes npm, que lo deja en rojo si hay
  un aviso, y escribe en su resumen la cobertura de `spacewise-cleaner` y `spacewise-rules` (con `cargo-llvm-cov`, sin
  umbral), sin que haga falta un push.
  - Request: derived: hallazgo 8 de seguridad y 5 de robustez
  - Verify: cmd `node scripts/check-workflows.mjs`
- **REQ-007** — Los ajustes se escriben sincronizados al disco antes del cambio de nombre. Un fichero de ajustes que la
  app rechazó (ilegible, no válido o demasiado grande) se conserva como `settings.json.bak` antes de que el siguiente
  guardado lo pise.
  - Request: derived: hallazgo 1 de robustez
  - Verify: test `src-tauri/src/settings.rs`
- **REQ-008** — Un error de Windows de disco lleno (112, 39) o de unidad que ya no está (21, 15, 55, 1167) en un
  análisis, al guardarlo o en una limpieza llega a la interfaz con su propio código y un mensaje que nombra la causa, en
  los dos idiomas, en vez del error genérico.
  - Request: derived: hallazgo 3 de robustez
  - Verify: test `crates/scanner`, `crates/cleaner`, `src-tauri`, `src/features`
- **REQ-009** — Tras un análisis normal completo, el proceso tiene como mucho 64 handles más que antes de empezar.
  - Request: derived: hallazgo 7 de robustez
  - Verify: test `crates/scanner/tests/handles.rs`
- **REQ-010** — Un análisis guardado truncado o con bytes alterados, y un registro de la MFT alterado, dan error o se
  saltan: nunca un pánico ni una reserva de memoria mayor que el límite.
  - Request: derived: hallazgo 6 de robustez
  - Verify: test `crates/scanner`
- **REQ-011** — El recorrido completo sobre la app compilada (analizar, explorar, previsualizar una limpieza) corre solo
  en un flujo de CI lanzable a mano y semanal.
  - Request: derived: hallazgo 2 de robustez
  - Verify: cmd ejecución del flujo `journey` en GitHub en verde
- **REQ-012** — La ventana no se puede encoger por debajo de 960x640 y a ese tamaño ninguna pantalla recorta ni solapa
  contenido.
  - Request: derived: hallazgo 3 de interfaz
  - Verify: cmd `pnpm playwright test e2e/layout.spec.ts`
- **REQ-013** — La primera vez que se abre la app sale una bienvenida que dice qué hace, qué no toca nunca y ofrece
  analizar; una vez cerrada no vuelve a salir, tampoco tras actualizar. No le sale a quien ya tiene ajustes o datos de
  una versión anterior.
  - Request: derived: hallazgo 1 de interfaz
  - Verify: test `src/features/welcome`, `src-tauri/src/settings.rs`
- **REQ-014** — Desde cualquier pantalla se llega a la guía en el idioma de la app, y la diferencia entre lo analizado y
  lo que cuenta Windows tiene una explicación a un clic.
  - Request: derived: hallazgos 2 y 6 de interfaz
  - Verify: test `src/app`, `src/features/summary`
- **REQ-015** — Los textos señalados dejan de usar jerga o tono de fallo: la fila de una herramienta de versión
  desconocida, el aviso de limpiezas que ahora no se pueden hacer, y «modo experto» y «datos personales» en Duplicados.
  El aviso informativo usa el estilo de información, no el de riesgo.
  - Request: derived: hallazgos 4, 5, 13 y 15 de interfaz
  - Verify: test `src/features/cleanup`, `src/features/duplicates`
- **REQ-016** — Todo texto de la interfaz web con una cantidad concuerda en singular y plural en los dos idiomas, y los
  idiomas disponibles salen de una sola lista.
  - Request: derived: hallazgos 10 y 11 de interfaz
  - Verify: test `src/i18n`
- **REQ-017** — `SECURITY.md`, el modelo de amenazas, la guía y la política de privacidad dicen lo que la app hace hoy:
  hay versiones publicadas, de dónde se lanza el ayudante, que un análisis como administrador guarda nombres de archivos
  de otras cuentas, y cuánta memoria usa. Las capturas de `docs/` son de esta versión.
  - Request: derived: hallazgos 9 y 11 de seguridad, 11 de robustez, 8 y 14 de interfaz
  - Verify: review
- **REQ-018** — `personal-harness sdd check` no lista cambios viejos sin cerrar ni con nombre no válido.
  - Request: derived: hallazgo 8 de robustez
  - Verify: cmd `personal-harness sdd check`

## Acceptance scenarios

### Scenario: portable en una memoria USB con exFAT

- **Given** la portable descomprimida en un volumen sin ACL
- **When** se abre y se analiza una unidad
- **Then** el análisis normal funciona, «Ver más como administrador» no se ofrece y la app explica que la carpeta no
  está protegida

### Scenario: corte de luz al guardar ajustes

- **Given** unos ajustes guardados
- **When** el guardado se interrumpe antes del cambio de nombre
- **Then** al abrir quedan los ajustes anteriores enteros

### Scenario: primera apertura

- **Given** una instalación sin ajustes
- **When** se abre la app
- **Then** sale la bienvenida; al cerrarla o al analizar no vuelve a salir

## Edge cases and failure behavior

- Carpeta del ayudante cuyos permisos no se pueden leer: se trata como abierta (no se eleva).
- Fichero de ajustes de un formato anterior: abre, conserva todo y la bienvenida no sale (ya es un usuario).
- `settings.json.bak` ya existe: se sustituye por el dañado más reciente; nunca se acumulan copias.
- Cancelar la ventana nativa de una tarea programada: error `Cancelled`, sin cambios en el almacén ni en Windows.
- Sin fichero de ajustes pero con historial o análisis guardados: cuenta como usuario anterior, sin bienvenida.
- El recorrido en CI (REQ-011) solo se puede comprobar tras un push, que decide el dueño: hasta entonces queda como no
  verificado; si el runner no admite la app, se retira con la evidencia.
- Ajustes de solo lectura (formato más nuevo): la bienvenida no sale y nada se escribe.

## Non-functional requirements

- Sin dependencias nuevas de Cargo ni de npm. Clippy sin `unwrap`/`expect`; `unsafe` solo en `ffi`.
- Paridad de claves `es`/`en`. Accesibilidad: la bienvenida y la ayuda pasan axe y se manejan con teclado.
- Las pruebas nuevas no dependen de la red ni de ser administrador, salvo las ya marcadas como tales.

## Non-goals

- Firma Authenticode de producción, Microsoft Store, licencia, prueba y cambio de nombre.
- Plurales de las ventanas nativas (ya usan «elemento(s)») y cambios en el protocolo del ayudante.
- Canal de soporte propio en «Acerca de» (falta la dirección).
- Idiomas nuevos, partir ficheros grandes, virtualizar listas, CSP sin `unsafe-inline`.
- Pruebas manuales en Windows 10, con lector de pantalla y en equipos de 8 GB.
- Cambiar la versión, etiquetar o publicar.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

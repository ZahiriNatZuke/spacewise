# Specification: Spacewise 0.4.1: comandos claros y cifras honestas en las guías

## Summary

Lo que la app ofrece para copiar se puede pegar en PowerShell y funciona; lo que son pasos a mano se
lee como texto, sin botón. En las limpiezas que la app ejecuta sola queda claro que las ejecuta ella.
Cada tarjeta cuenta solo lo que su acción libera y dice qué hay en la carpeta. La pantalla de
confirmar dice primero cuánto se libera al confirmar.

## Requirements

- **REQ-001** — El campo `command` de cada regla del seed es una línea que funciona pegada en
  PowerShell: empieza por un programa o cmdlet conocido y no lleva marcadores (`<x>`), menús (`>`)
  ni prosa. Los pasos a mano van en `steps_es` / `steps_en`.
  - Request: «¿Qué pinga hago yo copiando un texto que dice desinstalar desde Toolbox?»
  - Verify: test seed_commands_paste_in_powershell en crates/rules/tests/seed.rs
- **REQ-002** — Una regla `guide_only` tiene al menos uno de `command`, `steps_es` o
  `settings_uri`; `steps_es` y `steps_en` van juntos y con límite de longitud.
  - Request: derived: sin esto una guía puede quedar vacía al quitar la prosa de `command`
  - Verify: test validate_rule en crates/rules/tests/seed.rs
- **REQ-003** — La UI muestra los pasos a mano como texto sin botón «Copiar», en el idioma de la
  app, en «Para hacer a mano», en lo protegido y en la revisión.
  - Request: «Separar en las reglas el comando copiable de los pasos a mano, y que estos últimos no lleven botón»
  - Verify: test src/features/cleanup/cleanup-flow.test.tsx
- **REQ-004** — La línea que se copia para un comando que la app no pudo lanzar es pegable en
  PowerShell (`& 'ruta\programa.exe' args`; pip como `& 'python.exe' -m pip …`; npm, pnpm y yarn
  con su script) y nunca la línea interna de lanzamiento.
  - Request: «la línea copiada falla en PowerShell» (NuGet; pip con `KeyError: SPACEWISE_PIP_SITE`)
  - Verify: test manual_line en crates/cleaner/src/command.rs
- **REQ-005** — En los detalles de una limpieza que la app va a ejecutar no hay botón «Copiar»: se
  dice que la ejecuta Spacewise al confirmar. «Copiar» queda solo donde la persona tiene que actuar.
  - Request: «Si la aplicación ya sabe cuál es el ejecutable … ¿por qué pinga tengo que hacerlo yo manualmente?»
  - Verify: test src/features/cleanup/cleanup-flow.test.tsx
- **REQ-006** — La pantalla de confirmar pone primero lo que se libera al confirmar y aparte lo que
  va a la Papelera, diciendo que eso se libera al vaciarla.
  - Request: «me dice que lo que puede borrar son 2.2 gigas y que puede llegar a 50»
  - Verify: test src/features/cleanup/cleanup-flow.test.tsx
- **REQ-007** — Playwright: los navegadores descargados y los perfiles del navegador del MCP son
  dos reglas distintas; cada una cuenta solo sus carpetas y dice qué se pierde.
  - Request: «Si yo desinstalo eso, ¿se me rompe con MCP?»
  - Verify: test seed_rule_targets en crates/rules/tests/seed.rs
- **REQ-008** — Hugging Face: cada modelo o conjunto de datos descargado es una fila propia y la
  tarjeta dice que son modelos de IA (por ejemplo, los de Whisper) que se vuelven a descargar.
  - Request: «No sé qué es lo que estoy borrando»
  - Verify: test seed_rule_targets en crates/rules/tests/seed.rs
- **REQ-009** — JetBrains: la regla de Toolbox cuenta solo sus copias de seguridad y descargas (no
  los IDE instalados) y la de cachés deja limpiar cada carpeta de versión desde la app.
  - Request: «hasta 18,7 GB» contando los IDE instalados
  - Verify: test seed_rule_targets en crates/rules/tests/seed.rs
- **REQ-010** — Las demás guías del seed (Windows Update, Optimización de entrega, Docker, WSL,
  memoria virtual, hibernación, WinSxS, Windows.old, Package Cache, cargo, Papelera) cumplen REQ-001.
  - Request: «Revisar todas las reglas del fichero buscando el mismo fallo»
  - Verify: test seed_commands_paste_in_powershell en crates/rules/tests/seed.rs

- **REQ-011** — La pantalla de elegir comprueba las herramientas de las limpiezas por comando al
  cargar y dice en cada fila si Spacewise la ejecuta sola (verificada), si falta permiso (con el botón
  ahí mismo), si no es fiable, si está bloqueada o si no está instalada, con el motivo. Lo que no se
  puede ejecutar no se marca ni cuenta en la cifra; «Continuar» espera a la comprobación.
  - Request: «tiene que decirlo antes… ese espacio no se va a poder liberar porque falla tal cosa»
  - Verify: test vitest cleanup-flow «una herramienta sin permiso se dice al elegir…», «no fiable…», «no instalada…»
- **REQ-012** — Una herramienta que espera un candado (uv con la caché en uso) se corta a los 10 s y
  el resultado dice que estaba en uso; «Detener» corta al momento la herramienta en marcha.
  - Request: «la app se queda colgada en uv… Detener tampoco hace nada»
  - Verify: test crates/cleaner/tests/command.rs (a_tool_that_keeps_waiting_for_a_lock…, stopping_the_cleanup…)
- **REQ-013** — Mientras limpia, cada paso terminado sale en una lista con ✓ o aviso y lo que hizo; el
  paso en curso dice cuánto lleva. Después, cada herramienta da la cifra medida en el disco, no «hasta».
  - Request: «una lista en vivo con los ✓ y cuánto se eliminó en cada paso»; «quiero las cifras exactas»
  - Verify: test crates/cleaner/tests/plan.rs (each_item_gets_what_the_drive_won…); vitest cleanup-flow «0.4.1: mientras limpia…», «…cifra medida»
- **REQ-014** — Antes de confirmar, si lo que va a la Papelera de un disco pasa de su capacidad, se
  avisa (con la opción de borrarlo para siempre a sabiendas) y si obliga a Windows a borrar lo más
  antiguo de la Papelera, también. Si aun así algo no cupo, el resultado lo dice borrado para siempre.
  - Request: derived: los clips de Steam que Windows borró para siempre mientras la app decía «en la Papelera»
  - Verify: test vitest cleanup-flow «avisa antes si lo que va a la Papelera no cabe…», «…lo más antiguo…», «0.4.1: lo que no cupo…»
- **REQ-015** — Vaciar la Papelera muestra que trabaja (texto y barra animada) y al acabar cuánto quedó libre.
  - Request: «Vaciar la Papelera no da ninguna señal de que está trabajando»
  - Verify: test vitest cleanup-flow «0.4.1: mientras se vacía la Papelera…»
- **REQ-016** — El aviso de borrado definitivo no deja pulsar su botón sin marcar la casilla.
  - Request: «marqué todo… y la app dice que cancelé yo»
  - Verify: manual revisión del callback gate_primary (src-tauri/src/ffi/dialogs.rs) y prueba en la app instalada
- **REQ-017** — La pantalla de resultado dice de qué disco es.
  - Request: «miro D: y sale el resultado de C:»
  - Verify: test vitest cleanup-flow (driveOf)
- **REQ-018** — Al cambiar de disco se conserva la vista; con una unidad de nube elegida las vistas que
  no aplican quedan desactivadas.
  - Request: «la vista de abajo debe mantenerse y cargar el disco nuevo»
  - Verify: test vitest src/app/drive-switch.test.tsx, navigation.test.tsx
- **REQ-019** — Google Drive: la app no enseña cifras que no son las de la unidad; USB y discos
  externos se analizan y clasifican como los fijos, sin relajar protecciones de borrado.
  - Request: «O se hace bien o no se muestra»; «los USB… deben clasificarse como los discos fijos»
  - Verify: test crates/scanner/src/volumes.rs y vitest cloud (ver verification.md)
- **REQ-020** — Explorar: lo «pequeño» se mide frente a la carpeta abierta y el bloque de pequeños se
  puede abrir.
  - Request: derived: Roaming de 5,9 GB como «58 elementos pequeños» que no se pueden abrir
  - Verify: test crates/scanner/tests/tree_model.rs y SmallItems.test.tsx (ver verification.md)
- **REQ-021** — Todas las pantallas aprovechan el ancho; la barra de título se comporta como la de
  Windows (doble clic, menú de sistema, Alt+Espacio); las cargas se ven animadas.
  - Request: «parece roto»; derived: diseño adaptable y barra de título como la nativa, pedidos en la sesión
  - Verify: manual app real (recorrido journey-041) y test vitest titlebar.test.tsx, StateMessage.test.tsx; cargo test window/system_menu; app real
- **REQ-022** — Los textos dicen lo que pasa: «liberar» para espacio, condicional donde es hipótesis,
  es y en con el mismo sentido y marcadores.
  - Request: «en vez de podía es podría o podrían»
  - Verify: cmd node scripts/check-i18n-keys.mjs y review de textos
- **REQ-023** — Una línea para pegar nunca acaba sus comillas antes de tiempo (comilla simple o
  tipográfica en una ruta) ni empieza una palabra con `@`.
  - Request: derived: seguridad de lo que se copia (REQ-004)
  - Verify: test a_pasted_word_never_ends_its_quotes_early (crates/cleaner/src/command.rs)

## Acceptance scenarios

### Scenario: guía con pasos

- **Given** la regla de Package Cache en «Para hacer a mano»
- **When** se abre el grupo
- **Then** se leen los pasos como texto y no hay botón «Copiar» para ellos

### Scenario: limpieza que corre la app

- **Given** pnpm verificado en la revisión
- **When** se abren sus detalles
- **Then** se ve el comando y «Lo ejecuta Spacewise al confirmar», sin «Copiar»

## Edge cases and failure behavior

- Herramienta no instalada: se muestra la línea de la regla (`pnpm store prune`) para copiar.
- Herramienta parada (sin verificar): se copia la línea pegable con la ruta exacta.

## Non-functional requirements

- Seguridad: nada nuevo se ejecuta; las reglas que pasan a Papelera son `revisar` y no se preseleccionan.
- Accesibilidad: los pasos son texto normal, leído por lectores de pantalla.

## Non-goals

- Lanzar comandos de administrador nuevos o cambiar la verificación de herramientas.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

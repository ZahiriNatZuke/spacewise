# Specification: In-app help, guided tour and three more languages (0.7.0)

## Summary

La app se explica sola, sin internet, en cinco idiomas, y su ventana abre siempre a un tamaño que cabe en la pantalla.

## Requirements

- **REQ-001** — El botón «?» de la barra de título y F1 abren un panel de ayuda sobre la pantalla actual, por el tema de
  esa pantalla, sin red ni navegador. Se cierra con Escape, con su botón o con F1 y devuelve el foco.
  - Request: «Para tener la aplicación con la ayuda internamente»
  - Verify: test `src/features/help`
- **REQ-002** — El panel enseña la guía de `docs/guide.<idioma>.md` completa (índice, temas, enlaces internos) y un buscador
  sin distinguir tildes ni mayúsculas. El texto se pinta con elementos de React, nunca con HTML de la guía.
  - Request: «Para tener la aplicación con la ayuda internamente»
  - Verify: test `src/features/help`
- **REQ-003** — La fila «Guía de uso», «Leer la guía» de la bienvenida y «Saber más» abren el panel por su tema, no GitHub.
  - Request: derived: la ayuda es interna
  - Verify: test `src/features/about`, `src/features/summary`
- **REQ-004** — El recorrido con driver.js sigue `design/tour-script.md`: cada funcionalidad se explica paso a paso hasta
  completarla, con un solo elemento enfocado por clic. Corre sobre datos de ejemplo, rotulados como tales, y ninguna llamada
  llega al motor real ni se guarda nada en el perfil. Se lanza entero desde la bienvenida y la ayuda, y por funcionalidad desde cada tema; al acabar o
  saltarlo vuelve a la app real en la pantalla de partida, con sus análisis intactos.
  - Request: «primero definir el paso a paso de cómo completar cada una de las funcionalidades [...] qué elemento se hace foco en cada uno de los pasos»
  - Verify: test `e2e/tour.spec.ts`
- **REQ-005** — Panel y recorrido se manejan con teclado, pasan axe en claro y oscuro y respetan «reducir animaciones».
  - Request: «usabilidad y ya accesibilidad de la aplicación»
  - Verify: test `e2e/help.spec.ts`
- **REQ-006** — La interfaz está completa en portugués de Brasil, francés e italiano, con las mismas claves, los mismos
  `{parámetros}` y las formas de plural de cada idioma; se eligen en Ajustes y se detectan del idioma de Windows.
  - Request: «Aumentarle los idiomas a la interfaz: portugués, francés e italiano»
  - Verify: cmd `node scripts/check-i18n-keys.mjs` (claves, `{parámetros}` y plurales en los cinco)
- **REQ-007** — Las ventanas nativas, los avisos de las tareas programadas, los motivos de herramientas y los textos de las
  48 reglas salen en el idioma elegido, en los cinco.
  - Request: derived: un borrado no se confirma en un idioma distinto del de la app
  - Verify: test `cargo test -p spacewise-cleaner -p spacewise-cli -p spacewise`
- **REQ-008** — Cada traducción la revisa, texto a texto, alguien distinto de quien la hizo: ninguna cambia qué se borra, si
  se puede recuperar ni qué hace un botón, y usa los nombres que Windows da a la Papelera y demás en ese idioma.
  - Request: «una revisión al detalle de si una traducción literal rompe el contexto o el objetivo de la aplicación»
  - Verify: review
- **REQ-009** — La ventana abre centrada y sin salirse del área de trabajo de la pantalla, también cuando el mínimo de
  960x640 no cabe, y recuerda tamaño, posición y si estaba maximizada. Si esa pantalla ya no está, vuelve a centrarse.
  - Request: «no se calcula bien o algo así como el tamaño por defecto de la ventana o posicionamiento de la ventana»
  - Verify: test `src-tauri/src/placement.rs`
- **REQ-010** — Con la escala al 150 y 200 % en pantallas comunes (hasta 683x384 lógicos) ninguna pantalla recorta ni solapa
  contenido, en los cinco idiomas.
  - Request: «puntos de accesibilidad al menos pendientes»
  - Verify: test `e2e/layout.spec.ts`
- **REQ-011** — La versión es 0.7.0 en todos sus sitios, con CHANGELOG, README y guías al día.
  - Request: «Para sacar una 0.7»
  - Verify: cmd `node scripts/check-exact-versions.mjs` (dependencias y versión de la app)

- **REQ-012** — En cada paso del recorrido el foco coincide con su elemento y el mensaje queda entero en la ventana sin
  taparlo; el panel de ayuda cabe y se lee entero. Vale en ventana, maximizada y pantalla completa, en los tamaños de
  `design/tour-script.md`, y al cambiar de tamaño con un paso abierto.
  - Request: «que funcione bien tanto en ventana como pantalla completa como en diferentes resoluciones. Lo mismo con la ayuda»
  - Verify: test `e2e/tour.spec.ts`, `e2e/help.spec.ts`

## Acceptance scenarios

### Scenario: ayuda sin internet

- **Given** la app en francés, sin red, en Limpieza
- **When** se pulsa F1
- **Then** se abre el tema de limpieza en francés, sin abrir el navegador

### Scenario: portátil pequeño

- **Given** una pantalla de 1366x768 al 150 %
- **When** se abre la app
- **Then** la ventana entera cabe en el área de trabajo

## Edge cases and failure behavior

- Estado de ventana ilegible o fuera de toda pantalla: se ignora y se centra. No impide abrir.
- Regla sin texto en un idioma nuevo: sale en inglés; una prueba exige que no falte ninguno.
- Recorrido con un análisis o limpieza en marcha: no se ofrece hasta que acabe, y dice por qué.
- Elemento de un paso que no aparece en 3 s: se salta ese paso, sin dejar la pantalla bloqueada.
- Análisis o diálogo abierto al pulsar F1: con un diálogo modal la ayuda no se abre encima.

## Non-functional requirements

- Política de contenido sin cambios. Una sola dependencia nueva (driver.js, versión exacta).
- La ventana nunca se mueve entre que se ve y se usa: se coloca antes de enseñarla.

## Non-goals

- Ver «Out of scope» en `brief.md`.

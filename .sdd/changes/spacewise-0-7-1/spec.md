# Specification: Spacewise 0.7.1: texto de la interfaz sin selección, salvo lo que se copia

## Summary

Por defecto ningún texto de la interfaz se selecciona y el cursor es la flecha normal; los botones
y enlaces siguen con la mano. Solo se seleccionan, con cursor de texto, los textos que sirven para
copiar: rutas, comandos y huellas, la salida de las herramientas, los errores y avisos, la versión
y la compilación de Windows, los bloques de código de la ayuda, el informe de fallo y los campos
donde se escribe. En el detalle
del mapa la ruta además tiene un botón «Copiar».

## Requirements

- **REQ-001** — Todo texto de la interfaz es no seleccionable y con cursor normal por defecto
  (`user-select: none`, `cursor: default`); botones y enlaces mantienen su cursor de mano.
  - Request: «El por defecto es que en ninguna parte de la aplicación se puede seleccionar el texto de la interfaz»
  - Verify: test e2e/selection.spec.ts
- **REQ-002** — Los campos de texto (input de texto, búsqueda, número y hora; textarea) se
  seleccionan y llevan cursor de texto.
  - Request: derived: escribir y corregir lo escrito exige seleccionar dentro del campo
  - Verify: test e2e/selection.spec.ts
- **REQ-003** — Se seleccionan, con cursor de texto, solo los textos para copiar: rutas y nombres de
  fichero (limpieza, revisión, avance, lista de ficheros, historial, nube, mapa, ajustes), comandos,
  programa y SHA-256, salida de una herramienta en el terminal, código y bloques de la ayuda,
  informe de fallo, errores y avisos (`role="alert"` y clases de error), dirección de descarga de
  la actualización portátil, versión y compilación de Windows. Ningún otro elemento queda
  seleccionable.
  - Request: «solo permitir seleccionar en los textos que realmente son para copiar o podrían servir de algún tipo para copiar»
  - Verify: test e2e/selection.spec.ts
- **REQ-004** — El texto dentro de un control que se pulsa (botón, etiqueta de una casilla) no se
  selecciona aunque sea una ruta: pulsarlo hace su acción.
  - Request: derived: arrastrar para seleccionar dentro de una casilla la marcaría o desmarcaría
  - Verify: test e2e/selection.spec.ts
- **REQ-005** — El detalle del mapa ofrece «Copiar ruta», que copia la ruta completa y avisa si se
  copió o no.
  - Request: «y luego si aplica implementar la opción de copy»
  - Verify: test src/features/explorer/Explorer.test.tsx
- **REQ-006** — La versión sale como 0.7.1 (arreglo) en todos los manifiestos y el CHANGELOG lo
  cuenta; la guía de los cinco idiomas nombra «Copiar ruta».
  - Request: «con este ajuste sacaríamos la próxima versión, sería un fix»
  - Verify: cmd node scripts/check-exact-versions.mjs y revisión del CHANGELOG

## Acceptance scenarios

### Scenario: texto de la interfaz

- **Given** la app abierta en cualquier pantalla
- **When** la persona pasa el ratón o arrastra sobre un título, un aviso o una tarjeta
- **Then** el cursor es la flecha y no se marca texto

### Scenario: ruta para copiar

- **Given** el detalle de una carpeta en el mapa
- **When** la persona arrastra sobre la ruta o pulsa «Copiar ruta»
- **Then** la ruta se marca con cursor de texto, o queda en el portapapeles con el aviso «Copiado»

## Edge cases and failure behavior

- Si el portapapeles falla, «Copiar ruta» dice «No se pudo copiar» y no rompe el panel.
- Ctrl+A solo marca lo seleccionable.

## Non-functional requirements

- Sin colores ni tamaños literales en CSS; accesibilidad sin cambios (los lectores de pantalla leen
  igual el texto no seleccionable).

## Non-goals

- Menú contextual propio, copiar desde el mapa con el teclado, botones de copiar en cada ruta.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

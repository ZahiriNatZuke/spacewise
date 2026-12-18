# Specification: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Summary

NuGet se limpia, la interfaz recoge los comentarios de quien la prueba y la app permite informar de un problema. Un error
fatal puede llegar a GitHub sin datos personales y solo con permiso de la persona.

## Requirements

- **REQ-001** — La limpieza de NuGet termina bien y vacía sus cachés. Las carpetas de programas llegan solo a `dotnet` y salen de
  Windows, no del entorno heredado.
  - Request: derived: «aun sigue fallando la limpieza de nuget» (mensaje del dueño, 2026-12-17)
  - Verify: test `crates/cleaner/tests/child_env.rs`
- **REQ-002** — Tras un análisis hecho como administrador no se ofrece «Ver más como administrador». Vuelve a salir si el siguiente
  análisis es normal o si el elevado acabó siendo normal. Vale también para un análisis guardado.
  - Request: derived: brief, punto 2
  - Verify: test `src-tauri`, `src/features/summary`
- **REQ-003** — En todos los botones de la app, también los principales y los segmentados, el texto queda centrado en vertical con menos
  de 0,5 px de desvío a escala 100 %, y un píxel físico más a 125 y 150 %. Ningún texto queda pegado a un botón, a un borde o a otro texto: 8 px como mínimo.
  - Request: derived: «revisar en general los botones porque veo los textos que no están quedando alineados» (dueño, 2026-12-18)
  - Verify: cmd `pnpm playwright test`
- **REQ-004** — La barra lateral tiene «Duplicados» antes de «Historial» y ningún elemento lleva marca amarilla. Sin análisis vivo, la
  pantalla ofrece analizar. Durante una búsqueda se puede salir y volver sin perderla.
  - Request: derived: brief, punto 4
  - Verify: test `src/app`
- **REQ-005** — Cada grupo de duplicados sale plegado con el nombre del archivo, cuántas copias hay y cuánto se libera. Abierto enseña las
  copias con casilla, ruta y fecha, y un pie con lo marcado. Plegarlo no pierde lo marcado.
  - Request: derived: brief, punto 5
  - Verify: test `src/features/duplicates`
- **REQ-006** — En la limpieza en curso, título, tiempos (total y del paso), barra, terminal y «Detener» quedan fijos arriba y solo se
  desplaza la lista de pasos. La barra de progreso tiene un único efecto: la luz recorre el tramo ya completado, en su mismo
  color, y sin avance recorre la barra vacía. La terminal enseña solo la herramienta del paso actual, y se explica por qué su
  cifra puede no coincidir con lo ganado en el disco. Con poca altura la terminal se encoge para que la lista siga a la vista.
  - Request: derived: brief, puntos 6, 11 y 12, y «eso debería estar sticky arriba y que scrollee lo de abajo» (dueño, 2026-12-18)
  - Verify: test `src/features/cleanup`; recorrido en `e2e/`
- **REQ-007** — En la animación de carga el amarillo pasa al azar de una barra a otra, sin repetir la misma. Con «reducir animaciones» no se
  mueve.
  - Request: derived: brief, punto 7
  - Verify: test `src/components`
- **REQ-008** — En Historial lo que creció sale en rojo y lo que bajó en verde, siempre con su signo, en una etiqueta; la ruta es un enlace
  normal, sin icono. Los gráficos se rehacen: color con significado y leyenda, escala legible, valores al pasar o enfocar y
  columna elegida con aire. Se leen en claro y oscuro y no dependen solo del color.
  - Request: derived: brief, punto 8, y «los gráficos son terribles. Un solo color abajo casi no se ve» (dueño, 2026-12-18)
  - Verify: test `src/features/history`; capturas revisadas en los dos temas
- **REQ-009** — Ajustes ofrece el acento de Spacewise (por defecto) o el de Windows, para enlaces y selección. Todo acento cumple un contraste
  de 4,5:1 en claro y oscuro. El amarillo sigue solo en la acción principal.
  - Request: derived: brief, punto 9
  - Verify: test `src/lib`
- **REQ-010** — «Acerca de» enseña versión, repositorio, desarrollador y licencia.
  - Request: "la clásica de About, para saber, repo, versión, desarrollador"
  - Verify: test `src/features/settings`
- **REQ-011** — Desde «Acerca de» se informa de un error o se propone una idea: se abre GitHub con el formulario relleno con versión y
  Windows. La interfaz manda un identificador, nunca la dirección.
  - Request: "reporte de features, sugerencias, errores, que caigan directamente en GitHub"
  - Verify: test `src-tauri/src/shell_open.rs`
- **REQ-012** — Un error fatal (pánico del motor, fallo al arrancar o caída de la interfaz) deja un informe local con una lista cerrada de
  campos: versión, instalada o portable, compilación de Windows, arquitectura, idioma, tipo, lugar del código, mensaje y un id
  al azar de ese informe. El mensaje solo lleva texto fijo del programa o una plantilla conocida de Rust con números; cualquier
  otro se cambia por «mensaje omitido». El lugar es relativo al proyecto o el nombre de la dependencia. De la interfaz solo
  llega un tipo de una lista cerrada, nunca el texto del error. Sin carpeta de datos utilizable no hay informe. Que falte
  WebView2 no es un error fatal. La CLI y el ayudante de administrador quedan fuera.
  - Request: "sin información personal de la persona ni de la PC, o de la PC lo mínimo necesario"
  - Verify: test `src-tauri`
- **REQ-013** — Nada se envía sin permiso. En el primer error la app se difumina detrás y un aviso encima lo cuenta en lenguaje llano, sin
  archivo ni línea; «Ver todo lo que se envía» despliega el informe exacto. Se elige siempre, solo esta vez o nunca, sin
  destacar ninguna. «Solo esta vez» vale para lo que se enseña y su único reintento. «Nunca» borra lo pendiente, no guarda más y
  no abre ninguna conexión. El permiso se lee justo antes de cada envío. Se cambia en Ajustes, en Privacidad. Con los ajustes
  rechazados o en solo lectura la elección vale para la sesión y no reescribe el fichero.
  - Request: "Y esa opción se debe poder ajustar desde los settings en el tema de privacidad"
  - Verify: test `src-tauri`, `src/features/settings`
- **REQ-014** — El servicio intermedio acepta solo el esquema exacto, con tamaño máximo y sin campos extra, crea un issue y suma los
  repetidos en un contador del mismo issue. El mismo informe enviado dos veces cuenta una. Aplica un límite por origen y otro
  diario, sin guardar ni registrar direcciones IP ni el cuerpo. El texto recibido no puede mencionar a nadie ni dar formato. Un
  interruptor lo apaga con 410 y la app borra el informe sin reintentar.
  - Request: "que automáticamente eso genere un issue o lo que sea en GitHub"
  - Verify: test `services/reports`
- **REQ-015** — Los ajustes de la 0.4.2 se conservan al pasar al formato 6.
  - Request: derived: ajustes nuevos
  - Verify: test `src-tauri/src/settings.rs`
- **REQ-016** — La app, el README, las páginas de privacidad y seguridad y el modelo de amenazas describen las conexiones que existen.
  - Request: derived: hoy prometen que no hay informes de fallos
  - Verify: review
- **REQ-017** — Ajustes ofrece el fondo de la ventana: sólido (por defecto), mica o acrílico, los materiales de Windows 11. Se cambia al
  momento. El material va solo en el marco (barra de título y barra lateral); el contenido sigue opaco. Se queda sólido, y se dice por
  qué, en Windows anterior a 11 22H2, con los efectos de transparencia apagados o con contraste alto. Todo texto sobre material cumple
  4,5:1 sobre el peor fondo posible. Al abrir no parpadea.
  - Request: "que la aplicación tenga como opción visual este tipo de diseño que tienen las aplicaciones que son nativas de Windows"
  - Verify: test `src-tauri`, `src/features/settings`; capturas de la ventana real
- **REQ-018** — La app se renueva entera con las mismas reglas: el contenido es un panel sobre el marco, cada bloque tiene su superficie, un solo
  radio por nivel, el mismo ritmo de espacios y las mismas transiciones cortas. Ninguna pantalla tiene tarjetas dentro de tarjetas,
  texto pegado ni desplazamiento horizontal. Con «reducir animaciones» nada se mueve.
  - Request: "darle un aire más fresco, más vivo, más moderno"
  - Verify: cmd `pnpm playwright test`; capturas revisadas de todas las pantallas en los dos temas

## Acceptance scenarios

### Scenario: primer error fatal

- **Given** una instalación que nunca ha preguntado por los informes
- **When** el motor falla y la app sigue viva, o se vuelve a abrir
- **Then** se ve el aviso, el informe exacto se puede desplegar y no sale nada hasta elegir

## Edge cases and failure behavior

- Sin red o con el servicio caído, el informe queda guardado y se reintenta una vez en el siguiente arranque; después se borra.
- Un error al crear o enviar un informe no genera otro. Como máximo hay 5 informes guardados.
- «Borrar datos locales» borra también los informes.

## Non-functional requirements

- Ningún secreto en la app ni en el repo. El token del servicio solo puede escribir issues en este repo.
- Teclado, lector de pantalla y contraste alto en todo lo nuevo.

## Non-goals

- Telemetría, estadísticas de uso o envío del registro completo.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

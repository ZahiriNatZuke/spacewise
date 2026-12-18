# Specification: Spacewise 0.4.2: vista de terminal en vivo y resultados honestos al parar

## Summary

Mientras una herramienta externa limpia, la persona ve su comando, lo que responde y cuánto espacio va
liberando. Si la para a medias, el resultado dice lo que de verdad se liberó.

Evidencia de partida (2026-12-17, 0.4.1 instalada): `uv cache prune` corrió 364 s sobre una caché de unos
4 millones de ficheros, el registro anotó `disk_freed=2208587776` y la pantalla dijo «No se borró nada».

## Requirements

- **REQ-001** — Con una herramienta en marcha, entre la barra de progreso y el botón «Detener» sale una vista
  de terminal con el comando y las últimas líneas de su respuesta, actualizadas mientras corre.
  - Request: «Vista de terminal al limpiar: debajo de la barra de progreso y encima del botón, con el comando y su respuesta en vivo»
  - Verify: test (Rust: salida en vivo antes de que acabe el proceso; vitest: posición y contenido)
- **REQ-002** — Una limpieza que solo manda archivos a la Papelera no muestra esa vista.
  - Request: «no sale cuando solo se mandan archivos a la Papelera»
  - Verify: test vitest
- **REQ-003** — Si la herramienta no escribe nada, la vista dice que sigue trabajando, cuánto lleva y cuánto
  espacio ha ganado el disco desde que empezó.
  - Request: «Si la herramienta trabaja callada, enseña el tiempo que lleva y el espacio que va liberando.»
  - Verify: test vitest y Rust (el aviso llega sin salida nueva)
- **REQ-004** — La barra de «Vaciando la Papelera» va debajo del texto y alineada con su borde izquierdo.
  - Request: «Alinear la barra de carga con el texto de «Vaciando la Papelera».»
  - Verify: manual captura de pantalla
- **REQ-005** — Una herramienta parada a medias que liberó espacio no da «No se borró nada»: el resultado dice
  cuánto se liberó antes de parar.
  - Request: «Quitar el «No se borró nada» falso al parar una herramienta a medias.»
  - Verify: test Rust y vitest
- **REQ-006** — Al limpiar la caché de uv, la pantalla avisa de que puede tardar varios minutos.
  - Request: «Avisar de que uv puede tardar.»
  - Verify: test vitest
- **REQ-007** — Los 15 minutos cuentan solo el tiempo sin actividad; una herramienta que trabaja sigue, con un
  tope total de 2 horas para que una limpieza programada no quede colgada.
  - Request: «Evitar que el límite de 15 minutos corte una herramienta que sigue trabajando.»
  - Verify: test Rust
- **REQ-008** — La salida de la herramienta se trata como texto no fiable: sin secuencias de escape ni
  caracteres de control, con tope de líneas y de largo, y no se guarda en el registro.
  - Request: derived: la salida viene de un programa externo y llega a la pantalla
  - Verify: test Rust

## Acceptance scenarios

- **REQ-009** — Un disco ya analizado en la sesión conserva su análisis: al volver a él, en Resumen, Explorar o
  Limpieza, no se vuelve a leer ni sale como sin analizar, y sigue valiendo para limpiar.
  - Request: «Eso ya debería estar en memoria» y «fui a la pantalla del disco D y me salía como para analizar»
  - Verify: test Rust, vitest y e2e
- **REQ-010** — Alternar discos en Limpieza no da «No se pudo leer qué se puede limpiar» ni cambia de pantalla; si el
  motor ya no tiene el análisis, se abre el guardado.
  - Request: «de alternar los discos, llega un momento que salta solo me parece, a la pantalla de resumen»
  - Verify: test Rust, vitest y e2e
- **REQ-011** — La barra del disco elegido lleva los colores por categoría siempre que haya un análisis suyo, también
  tras cancelar otro.
  - Request: «Cuando regreso a C, eso no lo hace ahí.»
  - Verify: test vitest y e2e
- **REQ-012** — Toda pantalla llega al borde derecho de la ventana en 2560 px, también vacía, con error o analizando.
  - Request: «deben haber varios casos de que en alguna casuística deja de ocupar todo el ancho de la pantalla»
  - Verify: test e2e
- **REQ-013** — Desplegar una fila o «Protegido» no mueve ningún bloque de columna.
  - Request: «la columna del medio pasa a la derecha»
  - Verify: test e2e a 1500, 1920 y 2560 px
- **REQ-014** — Mientras se prepara la lista no se puede marcar nada y hay una barra de carga.
  - Request: «se debería bloquear la interfaz de que yo no pueda seguir marcando cosas»
  - Verify: test vitest
- **REQ-015** — Tras dar permiso a una herramienta se ve que se está comprobando otra vez, no el aviso anterior.
  - Request: «tiene que haber feedback visual»
  - Verify: test vitest
- **REQ-016** — Todas las esperas usan un solo cargador: las tres barras de la marca cambiando de largo. Las barras de
  progreso se mueven también mientras dura un paso. Con «reducir animaciones», solo un pulso.
  - Request: «no acabo de entender ese loader qué carajo es»
  - Verify: test vitest

- **REQ-017** — El formulario de «Programar» deja el mismo espacio entre todos sus bloques, a una o a dos columnas, y las
  dos columnas empiezan a la misma altura.
  - Request: «un fallo en el menú de programar tareas, donde no se repite el espaciado entre los elementos»
  - Verify: test e2e a 1000, 1280, 1600 y 2560 px

- **REQ-018** — La hora se escribe, se mueve con las flechas o se elige en un panel; acepta «8», «830» y «8:30».
  - Request: «El menú de selección de hora es terrible, muy básico»
  - Verify: test vitest

- **REQ-019** — Ajustes es una sola pantalla con una columna; el índice lleva a cada grupo y marca el que se lee.
  - Request: «todo el menú de configuraciones debería ser una sola pantalla»
  - Verify: test vitest y e2e

- **REQ-020** — El Historial enseña todas las limpiezas en un gráfico y el detalle de cada una en barras por tamaño, con lo
  que se quedó y por qué; las rutas quedan un nivel más abajo.
  - Request: «creo que es más fácil o más correcto o más visual representarlo con un gráfico»
  - Verify: test vitest y e2e

- **REQ-021** — Cada limpieza del Historial lleva el nombre de lo que limpió sin necesidad de un análisis abierto.
  - Request: derived: las capturas del Historial decían «Otra limpieza» en casi todo
  - Verify: test Rust y vitest

- **REQ-022** — Exportar el registro, cancelarlo o abrir una limpieza no mueve la otra columna del Historial.
  - Request: «cancelé y se desapareció todo lo que estaba a la derecha»
  - Verify: test e2e

- **REQ-023** — En Explorar, que otro disco acabe de abrirse por detrás no da «No se pudo leer esta carpeta».
  - Request: «estaba en C, cargando el último, cambia para D y salió este error»
  - Verify: test vitest

### Scenario: uv trabaja en silencio y se para

- **Given** una caché de uv grande y una limpieza en marcha
- **When** uv no escribe nada y la persona pulsa «Detener» tras liberarse 2 GB
- **Then** la vista enseñó el tiempo y los GB liberados, y el resultado dice que se liberaron 2 GB antes de parar

## Edge cases and failure behavior

- Un carácter UTF-8 o una secuencia de escape partidos entre dos lecturas no ensucian la vista.
- `\r` reescribe la línea (barras de progreso) en vez de añadir otra.
- Si no se puede medir el disco, la vista enseña solo el tiempo.
- Si falla la emisión del evento, la limpieza sigue igual.

## Non-functional requirements

- Como mucho un aviso cada 200 ms con salida nueva y uno por segundo sin ella.
- La vista no se lee entera en cada cambio con un lector de pantalla.

## Non-goals

- Vista de terminal en las limpiezas con permisos de administrador (van por el ayudante, sin salida en vivo).
- Buscar proyectos a más de un nivel de profundidad: se ofrece aparte.

## Traceability

Every requirement maps to a task in `plan.md` and to one row in `verification.md`;
`personal-harness sdd check <slug>` proves it.

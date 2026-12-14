# spacewise — Especificación de gráficos (T26)

Cumple REQ-014, REQ-017 y REQ-054. Respeta `design/direction.md` (aprobada) sin reabrirla. Valores legibles por máquina en `design/palette.json`. Método: skill `dataviz`; el color está validado con su validador (resultados al final).

## 1. Paleta categórica (8 colores, orden fijo)

El orden de la barra es el orden de los slots y no cambia nunca: el color sigue a la categoría, no a su tamaño. Si un disco no tiene una categoría, su slot queda vacío y las demás no se repintan.

| Slot | Categoría | Claro | Oscuro | Tinta de etiqueta (claro / oscuro) |
|---|---|---|---|---|
| 1 | Juegos | `#EC4647` | `#EB6263` | `#161B1D` / `#121617` |
| 2 | Aplicaciones | `#1F6DCA` | `#338CED` | `#FFFFFF` / `#121617` |
| 3 | Sistema | `#F47230` | `#E76624` | `#161B1D` / `#121617` |
| 4 | Desarrollo | `#00B894` | `#00A888` | `#161B1D` / `#121617` |
| 5 | Otros | `#AB8632` | `#BD9536` | `#161B1D` / `#121617` |
| 6 | Temporales y cachés | `#EE7FAC` | `#E24D8B` | `#161B1D` / `#121617` |
| 7 | Archivos personales | `#008A17` | `#0AAC23` | `#FFFFFF` / `#121617` |
| 8 | Nube | `#3398C2` | `#37A4D5` | `#161B1D` / `#121617` |

Las dos categorías restantes de REQ-014 no son colores:

- **Sistema y no contabilizado**: acero con rayado fino a 45° (claro `#5E6A6E` sobre fondo, oscuro `#8C979A`).
- **Libre**: canal vacío con filete de 1 px (claro `#788387`, oscuro `#6B7679`), sin relleno.
- **Zona protegida** (REQ-018): sobre cualquier categoría se superpone rayado a 135° en tinta 2 y un candado dibujado; el color de la categoría sigue visible debajo.

Sin morados ni azul-violeta (dirección). El amarillo grúa de acción (`#F2B200`) no se usa en gráficos: «Otros» es ocre (`#AB8632`) para no confundirse con el botón.

### Estado (reservado, nunca como serie)

| Estado | Claro | Oscuro | Marca fija |
|---|---|---|---|
| Seguro | `#1B7A3A` | `#4CC27A` | icono check + texto |
| Revisar | `#8A5A00` | `#E3A63A` | icono triángulo + texto |
| Riesgo / borrado definitivo | `#B42318` | `#FF7A6B` | icono octógono + texto |

El estado va en celda fija como marca más texto (dirección: «estado como marca en celda fija»), nunca solo color ni badge. Contraste sobre la superficie: 5,07 a 7,76:1.

## 2. Contraste (REQ-017)

- Superficie del gráfico: `#F7F8F6` (claro) y `#1A1F20` (oscuro). Valores y ejes en tinta (`#161B1D` / `#E6EAE8`) o tinta 2 (`#4C5659` / `#A3ADAF`, 7,08 y 7,26:1). El texto nunca lleva el color de la serie.
- Marcas en oscuro: los 8 con ≥ 4,5:1 sobre la superficie. En claro, Sistema (2,70), Desarrollo (2,38) y Cachés (2,38) quedan bajo 3:1, así que se aplica la regla de alivio: leyenda con nombre y cifra siempre visible, tooltip y vista de tabla. Todo segmento lleva además el filete de 2 px de superficie.
- Etiqueta dentro de un segmento: la tinta de la tabla, siempre ≥ 4,5:1 (mínimo 4,52, blanco sobre el verde claro). Si el segmento mide menos de 48 px de ancho, la etiqueta no entra y queda solo en leyenda y tooltip.
- Foco de teclado: anillo de 2 px `#0B6BCB` / `#6CB4FF` más halo (4,95 y 7,62:1).

## 3. Barra de estiba (REQ-014)

- Alto 56 px a todo el ancho, radio 0, filete de 2 px de superficie entre segmentos. Orden: slots 1 a 8, luego «Sistema y no contabilizado», luego «Libre».
- Costillas: línea de 1 px en tinta 2 al 35 % cada 10 GB, sobre los segmentos; escala en Archivo estrecho 12 px, cifras tabulares, debajo.
- Umbral de «Otros»: lo que pesa menos de `max(1 % de la capacidad de la unidad, 64 MiB)` se suma a la categoría «Otros» (slot 5) en la barra y en la leyenda en vez de salir con su categoría; es relativo al disco, no un tamaño fijo (decisión del 2026-12-02). Las cifras de «Otros» incluyen además el nodo «otros» que agrupa la poda.
- Segmento mínimo visible: 4 px (el tooltip dice el tamaño real; nunca desaparece una categoría con datos).
- Etiquetas dentro del segmento solo si mide ≥ 96 px (nombre y cifra, 12 px, peso 600, ancho 80). No hay etiquetas directas fuera: las sustituye la leyenda (excepción de la barra segmentada alta en la skill).
- Leyenda siempre presente (10 entradas): muestra de 12×12 px (con el rayado en las dos especiales), nombre, tamaño y porcentaje, en tinta normal, en el orden de la barra. Cada entrada es un botón enfocable; pasar el ratón o enfocar atenúa el resto al 35 %.
- Vista de tabla: la lista de la leyenda es la tabla equivalente; el botón «Ver como tabla» alterna.
- Categoría vacía: no sale en la leyenda. Las demás conservan su orden y su color.

## 4. Explorador: anillos (sunburst) y mosaico (treemap)

- **Color por categoría repartido por subcarpetas** (corrección obligatoria de APPROVED): cada bloque lleva el color de su categoría; una carpeta mixta se divide en sus hijos y no se pinta entera. Las carpetas sin categoría propia heredan la del padre.
- **Profundidad** (corrección obligatoria de APPROVED): el anillo exterior y el mosaico muestran al menos 3 niveles bajo la raíz visible. La poda agrupa lo pequeño en un bloque «N más» (acero rayado suave, no es categoría) y nunca recorta carpetas grandes. Umbral de detalle: bloque o arco ≥ 0,5 % del padre y, además, ≥ `max(1 % de la capacidad de la unidad, 64 MiB)` (relativo al disco, decisión del 2026-12-02; sustituye al 1,5 GB fijo).
- Marcas (enmienda de la 0.4): separación de 1 px de superficie entre bloques y entre arcos, radio 0, sin sombras. Los anillos reparten el radio disponible en partes fijas (centro hasta 0,31; luego 0,565, 0,795 y 1): el de dentro es el más ancho, porque lleva los nombres.
- Profundidad y hermanos (enmienda de la 0.4): el tono de la categoría no cambia; cada pieza se mezcla hacia el fondo según su nivel (0 %, 7 %, 13 %) y su puesto entre hermanos, en ciclos de 5 y con tope del 38 %. La tinta del rótulo se elige para llegar a 4,5:1 sobre cada mezcla. La validación de §7 es la de los tonos sin mezclar. Las mezclas también la pasan en los dos temas, salvo Otros y Nube en el tercer nivel en claro (croma 0,096 y 0,095, con el listón en 0,1); por eso los nombres, el panel y la leyenda acompañan siempre al color.
- Al señalar, la pieza cambia de relleno (14 %) y lo que ni la contiene ni está dentro baja al 35 % de opacidad tras 80 ms.
- Rótulos (enmienda de la 0.4): 11 px, medidos con la letra de verdad y solo donde caben (mosaico desde 72×28 px; en los anillos, nombre desde 56 px de arco y también tamaño desde 110 px). El nombre se corta con elipsis; en el mosaico, el tamaño va si queda sitio.
- Protegidas: rayado a 135° y candado de 14 px; sin menú de acciones.
- Distinción sin color: los bloques vecinos pueden ser de cualquier par de categorías y ningún juego de 8 tonos supera el listón en todos los pares (§7). Por eso nunca se depende solo del color: nombre en el bloque cuando cabe, migas de pan, tooltip con la categoría, leyenda siempre visible y patrones opcionales (§5).
- Señalar, enfocar y elegir son tres cosas (enmienda de la 0.4): el ratón solo señala; las flechas solo mueven el foco, un contorno de 2 px que no cambia el relleno; un clic o Espacio elige y el panel fijo habla de lo elegido; doble clic o Intro entra; Retroceso o Esc sube. El centro de los anillos también sube un nivel.
- Entre niveles: 360 ms con la geometría anterior retenida hasta que llega la nueva; con reducir animaciones, fundido de 80 ms.

## 5. Patrones (daltonismo, impresión, contraste forzado)

Con `forced-colors: active` o «Patrones» activado en Ajustes, cada categoría suma un patrón sobre su color: Juegos puntos, Aplicaciones rayas verticales, Sistema rayas horizontales, Desarrollo cuadrícula, Otros diagonal fina «/», Temporales y cachés rombos, Archivos personales puntos separados, Nube diagonal gruesa «/» (reparto de la 0.4, igual en el mapa, la barra y la leyenda; la diagonal «\» queda para lo protegido). Con patrones activos, «no contabilizado» pasa a acero liso con filete doble para no chocar con el rayado de la Nube.

## 6. Tooltip

> Enmienda de la 0.4, solo para Explorar: la etiqueta es corta (nombre, tamaño y porcentaje de la carpeta que la contiene, y si está protegida), sale al señalar con el ratón y no con el teclado. El resto está en el panel fijo, que no sigue al puntero.

- Aparece a los 120 ms del puntero o al enfocar con teclado; sigue al puntero a 12 px, se mantiene dentro de la ventana y no tapa el segmento. Superficie del gráfico, filete de 1 px, sombra solo de menú (8 px / 24 px), radio 4 px.
- Contenido: muestra de color y nombre de la categoría (14 px, tinta); nombre o ruta del bloque; tamaño (Archivo estrecho 600, cifras tabulares); porcentaje del padre y de la unidad; marca de estado si es protegido o se regenera. Texto siempre en tinta.
- Diana mínima de 24×24 px (el segmento de 4 px tiene una diana de 24 px). Se anuncia con `aria-live="polite"` al enfocar.
- Movimiento: según la dirección (estiba 420 ms; con reducir animaciones, fundido de 80 ms).

## 7. Resultado del validador (`validate_palette.js`)

Superficies reales de la dirección. Pares adyacentes (barra y anillos en orden):

| Tema | Banda de luminosidad | Croma ≥ 0,10 | CVD adyacente (≥ 8) | Visión normal adyacente (≥ 15) | Contraste ≥ 3:1 |
|---|---|---|---|---|---|
| Claro (`#F7F8F6`) | PASA | PASA | PASA, peor ΔE 11,2 | PASA, peor 18,0 | ALIVIO (Sistema, Desarrollo, Cachés) |
| Oscuro (`#1A1F20`) | PASA | PASA | PASA, peor ΔE 9,6 | PASA, peor 17,4 | PASA |

Todos los pares (`--pairs all`, relevante para anillos y mosaicos): no pasa en ningún tema, como cualquier juego de 8 tonos (la skill lo limita a 3 series para ese caso). Mitigación obligatoria: §4 y §5. El orden de slots se eligió por búsqueda exhaustiva (40 320 órdenes) para que los pares más cercanos (rojo y naranja) no sean adyacentes en la barra.

### Cambios respecto a la paleta base de `direction.md`

La paleta base no pasaba: croma demasiado bajo en Sistema y Otros (0,027 y 0,032), en oscuro varios tonos fuera de banda y pares indistinguibles (ΔE 1,4 CVD entre rosa y verde; 9,4 en visión normal entre cobalto y acero). Se mantuvieron los tonos de la dirección donde pasan y se cambiaron los grises: Sistema pasa de acero a naranja (el acero queda para «no contabilizado»), Otros de taupe a ocre, Juegos de óxido a rojo, Archivos personales de oliva a verde, Aplicaciones a un cobalto algo más oscuro. La dirección sigue en pie: color en cuarentena dentro de los gráficos, rayado de protegido, barra de estiba con costillas, sin morados ni degradados.

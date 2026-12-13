# Referencias de gráficos interactivos (anillos y mosaico)

Fecha: 2026-12-13. Solo investigación; no se tocó código. Las rutas son relativas al repo.

Queja del usuario (brief.md, sección Log, 2026-12-13): la vista de anillos se ve descuidada; textos muy grandes, bordes muy gruesos, hover «meramente básico», «elementos rotos» al navegar, transiciones «terribles», foco/outline «terrible», colores que chirrían. Pide tomar ejemplo de librerías y apps del mismo tipo.

Qué quedó sin verificar (dicho de entrada): el sitio de DaisyDisk rechazó las conexiones y Observable dio 429, así que de DaisyDisk solo hay lo que dicen los resultados de búsqueda, y de D3 se leyó el código fuente por la API de Observable. Los milisegundos de la propuesta (parte 4) son decisión de diseño, no cifras copiadas de ninguna referencia, salvo donde se cita.

## Parte 1. Qué hace hoy Spacewise

Todo vive en `src/features/explorer/`. Números de línea aproximados (±3).

| Aspecto | Hoy | Dónde |
|---|---|---|
| Hover | Un solo estado `hoverKey`; el bloque activo solo cambia el borde a 1,5 px en tinta (`data-active`). El relleno no cambia. El panel de detalle de la derecha sí se actualiza. Hay 250 ms de gracia al salir para poder llegar al panel. | `Explorer.tsx:231`, `:41`, `:437`, `:444-458`; `explorer.css` `.explorer-block[data-active]` (~92) |
| Atenuar lo demás | Definido en el diseño (`dimOpacity` 0,35) pero no se usa en el mosaico ni en los anillos al pasar el ratón; solo en la leyenda. | `design/palette.json:31`, `design/dataviz.md:61` |
| Foco | `outline: none` y el foco se pinta como borde de 2 px (`:focus-visible` sobre el propio path). Como cada pieza dibuja su borde en su turno, la pieza siguiente en el DOM tapa parte del borde de foco: el anillo de foco sale cortado en las uniones. | `explorer.css` ~101-107; orden de render `Explorer.tsx:871-895`, `:898-950` |
| Entrar | Clic o Enter/Espacio en un directorio con contenido; los bloques «otros» no se abren. Pide `getNode` de nuevo y repinta. | `Explorer.tsx:353-359`, `layout.ts:204-208` |
| Subir | Botón de flecha, migas de pan, Retroceso o Esc. El centro del anillo no es clicable (`aria-hidden`). | `Explorer.tsx:362-365`, `:371-378`, `:955-966` |
| Teclado | Tabulador único (roving), flechas derecha/izquierda entre hermanos, Abajo al primer hijo, Arriba al padre (solo si profundidad > 1, si no es «anterior»), Inicio y Fin. El foco vuelve al bloque del que se subió. | `Explorer.tsx:332`, `:370-412`, `:335-346` |
| Transición | Una animación CSS de toda el SVG: 240 ms, opacidad 0,4 a 1 y escala 0,985 a 1, solo con «no-preference». Como las piezas llevan `key` por nodo y los datos llegan tarde (`getNode` asíncrono), al navegar se ve primero el estado viejo o vacío y luego un salto. No hay interpolación entre niveles. | `explorer.css` ~72-86; `Explorer.tsx:248-262` |
| Etiquetas en anillos | Ninguna. Los arcos no tienen texto; solo el centro (tamaño y nombre recortado a 20 caracteres). Candado si el arco mide ≥ 18 px. | `Explorer.tsx:871-895`, `:955-966`, `:125` |
| Etiquetas en mosaico | Nombre y tamaño solo en la franja de 26 px de los bloques de primer nivel y en bloques que caben (`tileLabel`, ≥ 72×28 según el diseño). Cabecera 13 px negrita, pie 11 px. | `Explorer.tsx:167`; `explorer.css` ~136-148; `layout.ts:160` |
| Color | Relleno plano por categoría (8 tonos) sin variación por nivel, decisión escrita («sin tocar el tono»). Anillo del mismo nivel y hijos del mismo color se separan solo con un filete de 1 px del color de la superficie, que en oscuro parece una línea negra. «Otros» es gris acero al 50 %. | `design/dataviz.md:61`; `explorer.css` ~87-91, ~108-111 |
| Piezas pequeñas | La poda las agrupa en un bloque «N más» si pesan < 0,5 % del padre y < max(1 % de la unidad, 64 MiB); no se abre. Hasta 3 niveles. | `layout.ts:9`, `:51-67`; `design/dataviz.md:59` |
| Centro (anillos) | Radio 56 px; muestra tamaño de la raíz visible (18 px) y nombre (12 px). Fijo: no cambia al pasar el ratón y no sube de nivel. | `layout.ts:90-93`; `Explorer.tsx:955-966` |
| Geometría | Anillos de 28 px, arcos sin esquinas redondeadas, sin separación angular (solo el filete). | `layout.ts:90-122` |

Lo que se ve en las capturas del 2026-12-13 (mosaico, anillos, anillos con hover, anillos dentro de «Projects»):

- Con hover el único cambio visible en el arco es una línea blanca fina; el panel derecho es lo que reacciona. Parece un fallo de «no hay hover».
- Los anillos 2 y 3 del mismo color que el 1 se funden en una masa plana separada por líneas negras; no se lee la jerarquía.
- Los bloques «otros» (gris) son enormes en «Projects» (31 % de la carpeta) y compiten con los datos reales.
- El rayado de zona protegida y el verde saturado vibran juntos.
- El centro dice «Projects» pero no es botón; un usuario espera que clicar el centro suba.

## Parte 2. Qué hacen las referencias

Marcas: «(código)» es lo leído en el código o la documentación; «(buscador)» es lo que dicen los resultados de búsqueda sin abrir la página; «n/d» es que no lo encontré.

### Anillos

| Referencia | Hover | Entrar y salir (duración y curva) | Etiquetas | Color por nivel | Piezas pequeñas | Centro |
|---|---|---|---|---|---|---|
| [D3 zoomable sunburst](https://observablehq.com/@d3/zoomable-sunburst) (código) | Puntero de mano y título nativo con ruta y valor; sin cambio visual propio. | 750 ms (7500 con Alt, para depurar), curva por defecto de d3 (cúbica de entrada y salida). Los arcos interpolan sus ángulos y radios hacia el nuevo encuadre; los que quedan fuera pasan a opacidad 0. | Solo si el arco está en los dos anillos visibles y su área (radio × ángulo) supera 0,03; texto girado según el ángulo medio, y dado la vuelta en la mitad izquierda para que se lea derecho. | Un tono del arcoíris por cada hijo de la raíz; los descendientes heredan el tono. Opacidad 0,6 en carpetas y 0,4 en hojas: el nivel se lee por transparencia, no por otro color. | Se ocultan con la misma regla del área; sin grupo «otros». Separación angular de hasta 0,005 rad con radio de relleno de 1,5 × el radio. | Círculo transparente clicable: sube al padre. |
| [Apache ECharts, sunburst](https://echarts.apache.org/en/llms-documents/option-parts/option.series-sunburst.md) (documentación) | Estado `emphasis` con `focus` para resaltar el propio sector, sus ancestros o sus descendientes y atenuar el resto (las opciones están en la guía de opciones; no pude releer ese tramo). | `nodeClick: 'rootToNode'` por defecto: el sector pulsado pasa a ser la raíz. Las animaciones de actualización usan `animationDurationUpdate` y su curva; sin leer sus valores en esta pasada. | Rotación por defecto `radial` (también `tangential`, un ángulo o 0); `label.minAngle` oculta etiquetas de sectores estrechos; posición `inside`. | `levels` permite estilo propio por nivel (radio, color, etiqueta). Borde por defecto de 1 px blanco. | `minAngle` para etiquetas; los sectores no se agrupan solos. | Un botón de volver en el centro al entrar a un nodo (de memoria, no releído en esta pasada). |
| [Nivo, sunburst](https://nivo.rocks/sunburst/) (código) | Tooltip por defecto, personalizable. | `motionConfig` (muelle por defecto) y `transitionMode`; sin duración fija. | `arcLabelsSkipAngle` oculta etiquetas por ángulo; `arcLabelsRadiusOffset`. | `inheritColorFromParent` y `childColor` con modificadores (más claro, opacidad): el nivel se lee por modificador del color del padre. Radio de esquina (`cornerRadius`) y borde configurables. | n/d | n/d |
| [Highcharts, sunburst](https://api.highcharts.com/highcharts/plotOptions.sunburst) (código) | Estado `hover` propio; borde por defecto 1 px, `slicedOffset` de 10 px para sacar un sector. | `allowTraversingTree` (apagado por defecto): al pulsar, el nodo pasa a ser la raíz; hay migas de pan para volver. | Etiquetas por nivel; rotación configurable. | `levels` con variación de color por nivel (no leí el valor por defecto). | n/d | Se puede volver con las migas. |
| [DaisyDisk](https://daisydiskapp.com/guide/4/en/UnderstandingSunburst/) (buscador; el sitio no respondió) | Apuntar a una carpeta muestra su contenido en la barra lateral; pasar el puntero por el nombre de una subcarpeta en la lista hace parpadear su segmento. | Animación «florecer» al cambiar de mapa, descrita por los autores como ayuda para ver las relaciones entre carpetas, no como adorno; sin cifras publicadas. | n/d | Carpetas en color, ficheros en gris; segmentos ordenados por tamaño. | Los elementos muy pequeños se juntan en segmentos semitransparentes. | Un clic en el centro sube al padre. |
| [Filelight](https://github.com/KDE/filelight) (código de `map.cpp`) | Información completa del fichero al pasar el puntero (buscador). | n/d | Margen para etiquetas arriba y abajo; la regla exacta no está en ese fichero. | Tono según el ángulo de inicio; el brillo baja 0,04 por nivel (variación de nivel muy suave); ficheros con saturación 17 (casi grises). | Un segmento se oculta si abarca menos de unos 3 grados efectivos (comentario del código, ligado a 3 px de diámetro exterior); lo oculto se agrupa en «N ficheros, tamaño medio X». | n/d |

### Mosaico

| Referencia | Hover | Entrar y salir (duración y curva) | Etiquetas | Color por nivel | Piezas pequeñas | Centro o cabecera |
|---|---|---|---|---|---|---|
| [D3 zoomable treemap](https://observablehq.com/@d3/zoomable-treemap) (código) | Sin efecto propio; puntero de mano en bloques con hijos. | 750 ms, sin curva fijada. El grupo viejo se desvanece y el nuevo aparece (opacidad 0 a 1 y 1 a 0); al subir, el padre se inserta por detrás. | Nombre en negrita más valor al 0,7 de opacidad, recortado a su celda con `clip-path`; el texto se parte por mayúsculas. | Gris plano: carpeta #ccc, hoja #ddd, cabecera blanca; el nivel se lee por el borde blanco. | n/d | Franja de 30 px con la ruta; al pulsarla sube. |
| [ECharts, treemap](https://echarts.apache.org/en/llms-documents/option-parts/option.series-treemap.md) (documentación) | `emphasis` con `focus` (por defecto `none`) y `blurScope`. | `nodeClick: 'zoomToNode'` por defecto, `roam` activo (zoom y arrastre con la rueda); con `leafDepth` entra a modo de «bajar un nivel». | `upperLabel` (cabecera, 12 px por defecto, 20 px de alto) separada de la etiqueta interior. | `levels` con `colorSaturation`, `colorAlpha` y `colorMappingBy` (por defecto `index`): cada nivel cambia saturación o transparencia de forma controlada. | `visibleMin` por defecto 10 px²: por debajo no se dibuja; `childrenVisibleMin` oculta hijos pequeños. | Migas de pan de ECharts para subir. |
| [Nivo, treemap](https://nivo.rocks/treemap/) (código) | Tooltip por defecto. | `motion` (muelle). | `labelSkipSize` oculta etiquetas pequeñas; `parentLabel` para carpetas. | `colors` y `colorBy`; `nodeOpacity`; `innerPadding` y `outerPadding`. | `labelSkipSize`. | n/d |
| [Highcharts, treemap](https://www.highcharts.com/docs/chart-and-series-types/treemap) y su [API](https://api.highcharts.com/highcharts/plotOptions.treemap) (código) | Estado `hover` por nodo (valores no leídos). | `allowTraversingTree` con migas de pan; mezcla de algoritmos por nivel (`levels.layoutAlgorithm`). | Etiquetas centradas por defecto; cabeceras de grupo con `dataLabels.headers`. | `levels` por nivel. | `opacity` 0,15 por defecto para nodos no destacados. | Migas de pan. |
| [WizTree](https://www.ghacks.net/2017/09/13/wiztree-3-10-new-keyboard-shortcuts-visual-treemap-mode/) y [novedades](https://www.diskanalyzer.com/whats-new) (buscador) | Nombre, ruta y tamaño al pasar el puntero; un clic lleva a esa entrada del árbol. | Doble clic para entrar; zoom con F10/F11 o más/menos del teclado numérico; las novedades dicen que el zoom «ahora es animado» y se puede apagar en Opciones. | n/d | Color por tipo de fichero, personalizable; degradado opcional. | n/d | n/d |
| [GrandPerspective](https://grandperspectiv.sourceforge.net/HelpDocumentation/Views.html) (buscador) | n/d | Hay animación de entrada (un registro de cambios menciona un fallo de píxeles negros durante el zoom). | n/d | n/d | Un rectángulo puede representar un grupo de ficheros. | Cada ventana muestra una carpeta. |

### Lo que se repite en las mejores

1. **El nivel nuevo se anima desde el anterior, no se redibuja.** D3, DaisyDisk, WizTree y GrandPerspective interpolan o desvanecen; ninguno vacía el dibujo y lo vuelve a pintar.
2. **El centro (o la cabecera) sube.** D3, DaisyDisk y ECharts lo hacen; en D3 es un círculo transparente, en DaisyDisk un clic en el centro.
3. **El nivel se lee por un cambio pequeño de opacidad, brillo o saturación del tono del padre**, no por otro color (D3 0,6 y 0,4; Filelight 0,04 de brillo por nivel; ECharts y Nivo con modificadores por nivel).
4. **Etiquetas solo cuando caben, con regla numérica** (área, ángulo mínimo, tamaño mínimo): D3 área > 0,03, ECharts `minAngle`, Nivo `arcLabelsSkipAngle` y `labelSkipSize`.
5. **Lo diminuto se agrupa o se oculta con umbral en píxeles o grados**, no con un porcentaje: Filelight unos 3 px de diámetro exterior, ECharts 10 px², DaisyDisk segmentos semitransparentes.
6. **Los bordes son finos** (1 px en ECharts y Highcharts por defecto; 0,005 rad de separación en D3).

## Parte 3. Colores: por categoría y por nivel sin chirriar

Diagnóstico. Hoy cada categoría es un relleno plano y saturado; los tres anillos de una misma categoría se funden en una masa, el único separador es una línea del color de la superficie (que en oscuro parece negra) y «otros» es un gris acero al 50 % que pesa más que los datos. Las mejores referencias no cambian de color por nivel: cambian un poco la transparencia, el brillo o la saturación del tono del padre (D3 0,6 y 0,4; Filelight 0,04 de brillo por nivel; ECharts `colorSaturation` y `colorAlpha` por nivel; Nivo `childColor`).

### Propuesta

1. **Identidad intacta.** El nivel 1 usa exactamente los 8 colores de `design/palette.json` (claro y oscuro), con los mismos matices, el mismo orden y sin morados. La leyenda, la barra de estiba y el panel de detalle no cambian.
2. **El nivel se lee con una mezcla pequeña hacia la superficie**, en el espacio `oklab` de CSS (que ya conoce el motor de la ventana):
   `fill = color-mix(in oklab, var(--color-cat-X) calc(100% - T), var(--color-surface))`
   con T = 0 % en el nivel 1, 7 % en el nivel 2 y 13 % en el nivel 3. Se usa mezcla y no `fill-opacity`, para que el rayado de zona protegida y los patrones de categoría se vean igual y no se transparente el fondo.
3. **Por qué esos números y no los 0,6 y 0,4 de D3.** `design/dataviz.md` §7 dejó medido el peor par adyacente: en oscuro, ΔE 17,4 (visión normal, mínimo 15) y 9,6 (daltonismo, mínimo 8); en claro, 18,0 y 11,2. Mezclar dos colores hacia el mismo punto en `oklab` reduce sus diferencias en proporción lineal (factor 1 − T). Con T = 13 %: 17,4 × 0,87 = 15,1 (pasa), 9,6 × 0,87 = 8,35 (pasa). Un T mayor rompe la validación de la paleta. Es un cálculo, no una medida: hay que volver a pasar `validate_palette.js` con los tres niveles antes de darlo por bueno (Parte 5).
4. **Alternativa B si se quiere más separación de niveles**: T = 0 / 14 / 26 %. Rompe el mínimo para pares adyacentes (queda en la situación que ya existe para «todos los pares», que el diseño resolvió con nombres, leyenda y patrones). Decisión del dueño; la recomendada es la A.
5. **Hover y foco no usan el borde sino el relleno**: el hover mezcla 14 % hacia `--color-ink` (aclara en oscuro, oscurece en claro, siempre se nota); ver Parte 4.
6. **«N más»**: ya no es gris acero. Es el tono del padre con T = 40 % (más pálido que los hermanos, para que se lea «resto») más rayado a 45° fino de 1 px, trazo en tinta al 18 %, paso de 8 px. Sigue sin ser categoría ni abrirse.
7. **Zona protegida**: el rayado a 135° y el candado se quedan (REQ-018), pero con el trazo de 1 px en tinta al 35 % y un paso de 8 px en vez de 6, y candado solo si el arco mide ≥ 24 px. Hoy vibra junto al verde saturado de «Archivos personales».
8. **Separación entre piezas**: un filete de 1 px del color de la superficie con `stroke-linejoin: round` y sin ningún otro borde. El borde de «activo» en tinta de 1,5 px desaparece (lo sustituye el relleno), así que ningún borde es más grueso que 1 px salvo el anillo de foco, que es una pieza aparte (Parte 4). Esquinas redondeadas de 2 px en los arcos como en Nivo `cornerRadius`: opcional; `design/dataviz.md` dice radio 0, por tanto es una enmienda a pedir.
9. **Etiqueta sobre el relleno mezclado**: la tinta de `labelInk` está validada para el color pleno. Con T > 0 hay que elegir, en tiempo de dibujo, entre la tinta oscura y la clara la que dé ≥ 4,5:1 sobre el color mezclado (una función de luminancia relativa de 8 líneas).
10. **Contraste contra la superficie**: la mezcla lo baja un 13 % en el nivel 3. En oscuro todos pasaban con ≥ 4,5:1, así que quedan por encima de 3:1; en claro ya había alivio para Sistema, Desarrollo y Cachés y se mantiene (nombre, leyenda, tooltip).

### Enmiendas que pide a `design/dataviz.md`

- §4 «Profundidad sin tocar el tono»: pasa a «mezcla hacia la superficie de 0/7/13 %, validada».
- §4 «filete de 2 px» y `gapPx: 2` en `palette.json`: pasa a 1 px en los anillos y el mosaico.
- §4 «Foco: anillo de 2 px por fuera del bloque»: se mantiene el valor, cambia cómo se dibuja (Parte 4).

## Parte 4. Propuesta de interacción

Todas las duraciones son propuestas para esta app de escritorio. Usan los tokens que ya hay: `--duration-hover` 120 ms, `--duration-level-change` 240 ms (se sube a 360 ms para el cambio de nivel), `--ease-out` `cubic-bezier(0.22, 1, 0.36, 1)`, `--color-focus`.

### 4.1 Hover

| Qué | Especificación |
|---|---|
| Relleno | Mezcla 14 % hacia `--color-ink`; transición de 120 ms con `--ease-out`. Se quita el borde de «activo». |
| Contexto | Tras 80 ms de permanencia (para no parpadear al cruzar piezas), la pieza, sus antepasados y sus descendientes quedan al 100 % y el resto baja a `dimOpacity` 0,35 en 160 ms; al salir vuelve en 120 ms, con la gracia de 250 ms actual hacia el panel. Es lo que ECharts llama `focus` y D3 llama resaltar la ruta. En el mosaico solo se aclara la pieza (los hijos ya están dentro del padre). |
| Salida de 3 px | Opcional, solo anillos: el radio exterior del arco aumenta 3 px (Highcharts usa 10 px con `slicedOffset`); se recalcula un solo `arcPath`. |
| Puntero | `pointer` si se puede entrar, `default` en «N más» y hojas. |
| Tooltip | Como ya especifica `design/dataviz.md` §6: a los 120 ms, 12 px del puntero; con teclado, inmediato. |
| Centro | Mientras hay una pieza en hover o foco, el centro muestra su nombre (11 px, recortado), su tamaño (16 px, 600, cifras tabulares) y su porcentaje del padre; al salir, vuelve a la raíz visible. Fundido de texto de 80 ms. Es lo que hacen DaisyDisk (barra lateral) y Filelight (información al apuntar). |

### 4.2 Transición animada entre niveles

Se hace sin dependencias: un `requestAnimationFrame` que interpola, por clave de pieza, los números que ya calcula `layout.ts` (`x0, x1` y radios para los arcos; `x, y, ancho, alto` para el mosaico) y regenera el `path` con `arcPath`, que siempre tiene la misma forma (M, A, L, A, Z). Curva: `easeOut` con los mismos puntos que `--ease-out`.

**Entrar a un nodo (anillos), 360 ms:**

- 0 a 360 ms: los arcos del nodo y de sus descendientes pasan de su ángulo y anillo actuales al encuadre nuevo: el nodo ocupa el círculo completo en el anillo 1 y sus hijos en el 2 y el 3. Es la fórmula del D3 zoomable sunburst (ángulos reescalados al intervalo del nodo y radios desplazados un anillo).
- 0 a 140 ms: los arcos que no pertenecen al nodo bajan a opacidad 0 y se retiran.
- El anillo 3 nuevo no existe todavía en memoria (hoy llega por `getNode`): se empieza a animar enseguida con lo que ya se tiene (dos niveles bajo el nodo) y el anillo 3 entra con fundido de 160 ms cuando llegue el dato, nunca antes de los 200 ms. Esto elimina el vacío o el salto de hoy.
- Etiquetas: se ocultan al empezar y reaparecen 120 ms después de terminar.
- Centro: fundido cruzado de 120 ms a partir de los 120 ms.

**Subir:** el recorrido inverso: el nodo actual se expande en el anillo del padre y los hermanos entran con fundido de 120 a 360 ms. Para eso hay que guardar la vista del padre al bajar (la miga de pan ya guarda el id; basta guardar también el resultado de `getNode`).

**Mosaico, 320 ms:** el rectángulo pulsado se interpola hasta el escenario completo; los vecinos se desvanecen en 120 ms; el texto de las piezas reaparece con fundido de 120 ms desde los 200 ms. Al subir, a la inversa.

**Reglas comunes:**

- Un clic durante una animación la lleva al estado final en un fotograma y empieza la siguiente (nunca se encolan).
- Con más de unas 400 piezas se cae a fundido de 120 ms (el coste del `path` por fotograma crece con el número).
- El foco de teclado pasa a la pieza de destino al empezar la animación, no al terminar (hoy se fuerza tras el repintado: `Explorer.tsx:335-346`).
- Solo se aplica con `prefers-reduced-motion: no-preference`.
- Alternativa más barata a verificar: la propiedad CSS `d: path(...)` con `transition` interpola trayectos de igual estructura en motores Chromium. No se probó aquí; el riesgo es el indicador de arco grande (0/1), que salta en vez de interpolar.

### 4.3 Foco

- El anillo de foco deja de ser el borde de la pieza: es una forma propia, copia del mismo `path`, que se dibuja la última dentro del SVG (por tanto encima de todos los vecinos), con `fill: none`, `pointer-events: none` y dos trazos: uno de 4 px en el color de la superficie (halo) y encima uno de 2 px en `--color-focus` (`#0B6BCB` claro, `#6CB4FF` oscuro, 4,95 y 7,62:1 ya medidos). Así nunca queda cortado por un vecino ni se pierde sobre ningún relleno.
- Solo con `:focus-visible` (teclado). El clic con ratón no deja anillo; lo que se ve entonces es el hover y el centro.
- Aparece al instante (0 ms); no se anima el movimiento del foco para no arrastrar.
- Los controles HTML de la vista (botón de subir, migas, conmutador Mosaico y Anillos, «Buscar duplicados») ya usan `outline` de `global.css`; se deja igual.

### 4.4 Etiquetas en los arcos

| Regla | Valor |
|---|---|
| Tipografía | 11 px, peso 600 (hoy 12 a 13 px y en el centro 18 px). Centro: 16 px el tamaño, 11 px el nombre. Cifras tabulares. |
| Colocación | Texto sobre el arco medio (`<textPath>`); los arcos de la mitad inferior se recorren al revés para que el texto no quede cabeza abajo (el D3 hace lo mismo girando 180° en la mitad izquierda). |
| Cuándo se muestra | Longitud del arco en el radio medio ≥ 56 px: nombre recortado con elipsis. ≥ 110 px: nombre y, en la segunda línea, tamaño. Debajo de 56 px, nada. Equivale a la regla del D3 (área > 0,03) y a `minAngle` de ECharts, pero en píxeles. Mantiene el diseño actual de 56 px. |
| Tinta | La de contraste (Parte 3, punto 9). Nunca el color de la serie. |
| Mosaico | Cabecera de 26 px: nombre 12 px 600 y tamaño 11 px a la derecha; solo en bloques de primer nivel y en piezas ≥ 72×28 px. |
| Durante la animación | Ocultas (ver 4.2). |

### 4.5 Piezas diminutas

- Umbral en píxeles, además del actual en porcentaje: un arco con menos de 4 px de longitud en su radio exterior (el mínimo visible que ya fija el diseño para la barra; Filelight usa unos 3 px) no se dibuja solo. Como los hermanos van ordenados por tamaño, los diminutos quedan juntos al final del padre y se agrupan en un único arco «N más», contiguo y legible.
- El arco «N más» (Parte 3, punto 6) lleva en su tooltip el número de elementos y su tamaño medio («31 elementos pequeños, 0,8 GB de media»), como el «N ficheros, tamaño medio X» de Filelight. No se abre; el panel de detalle muestra su contenido en lista.
- Mosaico: una pieza de menos de 8×8 px se agrupa igual (ECharts oculta por debajo de 10 px² con `visibleMin`; esa cifra es demasiado pequeña para una diana).
- La diana de 24 px del diseño no cabe en un arco de 4 px: se asegura el acceso con el teclado (flechas) y con el panel de lista.

### 4.6 Centro

- Cuando se está dentro de una carpeta, el centro es un botón: «Subir a <nombre del padre>», con icono de flecha de 14 px sobre el nombre, hover de relleno `--color-surface-2` en 120 ms y puntero de mano. Un clic sube. Es lo que hacen DaisyDisk y el D3.
- En la raíz del disco es solo informativo (sin hover y sin puntero de mano).
- Es una pieza enfocable con `role="button"` y `aria-label`, con Tab después de los arcos. Los controles actuales (flecha y migas) se mantienen.
- Cuando hay hover o foco en un arco, muestra la información de ese arco (4.1).

### 4.7 Teclado

| Tecla | Efecto |
|---|---|
| Izquierda y Derecha | Hermano anterior o siguiente, en el orden angular y con vuelta. |
| Abajo | Primer hijo (el mayor). |
| Arriba | Padre. En el nivel 1 no hace nada (hoy cae en «hermano anterior», que confunde). |
| Enter y Espacio | Entrar. |
| Retroceso y Esc | Subir un nivel; en la raíz del disco no hacen nada. |
| Inicio y Fin | Primer y último hermano. |
| Tab | Sale del gráfico (un solo punto de tabulación, como hoy). |

- Al entrar, el foco pasa al primer hijo; al subir, a la pieza de la que se vino (ya ocurre hoy).
- Un `aria-live="polite"` anuncia el cambio de nivel («Dentro de Projects, 78,4 GB») y, al mover el foco, el `aria-label` ya existente.
- Mosaico: se puede ofrecer además navegación espacial con las flechas (la pieza más cercana en esa dirección). No es imprescindible.

### 4.8 `prefers-reduced-motion: reduce`

- Sin interpolación espacial: cambio de nivel con fundido cruzado de 80 ms (el mismo valor de `design/dataviz.md` §6).
- Sin salida de 3 px. Los cambios de relleno y la atenuación de contexto pasan a 80 ms.
- Los fundidos de etiquetas se reducen a 0 ms (aparecen al terminar).
- Hoy solo se anima con `no-preference` (`explorer.css` ~72); esa guarda se mantiene.

## Parte 5. Detector y verificaciones pendientes

- **Detector de Impeccable (`impeccable detect`)**: estaba instalado en `~/.impeccable/bin`. Se ejecutó sobre `src/features/explorer/` con la versión instalada (sin descargar nada, sin `npx`): resultado vacío (`[]`, salida 0), es decir, ningún antipatrón detectado. No dice nada del problema de interacción que describe el usuario, porque el detector mira el código estático y no el comportamiento.
- **Volver a validar color**: pasar `validate_palette.js` de la skill `dataviz` con los tonos mezclados al 7 y 13 % en claro y oscuro (Parte 3), y confirmar los contrastes de las etiquetas.
- **Probar la animación en la app real** (CDP, como en las pruebas existentes) con una carpeta de más de 400 piezas, antes de fijar el tope.
- **Sin verificar en esta pasada**: DaisyDisk (sitio inaccesible); valores por defecto de animación y `emphasis.focus` de ECharts, `states.hover` y `colorVariation` de Highcharts, y `motionConfig` de Nivo (documentación truncada); detalles de GrandPerspective.

## Biblioteca pequeña, aparte

- No hace falta ninguna. `d3-hierarchy` (ya instalada) calcula los diseños; la interpolación son unas líneas propias; la curva ya existe como token CSS.
- Si se quisiera una: `d3-interpolate` pesa unos 17,8 kB minificada (6,9 kB comprimida con gzip, según [Bundlephobia](https://bundlephobia.com/package/d3-interpolate@3.0.1), con `d3-color` incluido). Ahorraría poco: solo la mezcla de color y los números, que ya resuelve `color-mix` y un `lerp`. `d3-transition` no conviene: trabaja sobre `d3-selection` y pelea con React por el DOM.

## Fuentes

- D3 zoomable sunburst: https://observablehq.com/@d3/zoomable-sunburst (leído por la API de Observable)
- D3 zoomable treemap: https://observablehq.com/@d3/zoomable-treemap (ídem)
- ECharts sunburst: https://echarts.apache.org/en/llms-documents/option-parts/option.series-sunburst.md
- ECharts treemap: https://echarts.apache.org/en/llms-documents/option-parts/option.series-treemap.md
- Nivo: https://nivo.rocks/sunburst/ y https://nivo.rocks/treemap/
- Highcharts: https://api.highcharts.com/highcharts/plotOptions.sunburst, https://api.highcharts.com/highcharts/plotOptions.treemap, https://www.highcharts.com/docs/chart-and-series-types/treemap
- DaisyDisk: https://daisydiskapp.com/guide/4/en/UnderstandingSunburst/ y https://daisydiskapp.com/blog/the-birth-of-daisydisk/ (vía buscador)
- Filelight: https://github.com/KDE/filelight (`src/radialMap/map.cpp`) y https://userbase.kde.org/Filelight
- WizTree: https://www.ghacks.net/2017/09/13/wiztree-3-10-new-keyboard-shortcuts-visual-treemap-mode/ y https://www.diskanalyzer.com/whats-new
- GrandPerspective: https://grandperspectiv.sourceforge.net/HelpDocumentation/Views.html

# spacewise — Contrato de dirección visual (T25)

Estado: **maqueta lista, pendiente de aprobación del usuario**. Producto y supuestos: `design/PRODUCT.md`.
Modo de la superficie: **Operate** (app de trabajo). El mundo aporta solo tipografía, paleta, densidad y un gesto propio; la navegación y los controles son los estándar de una app de Windows 11.

## Cómo se eligió

Flujo de `impeccable` (new-work, modo operate). Candidatos propios del mundo del usuario, por resonancia:
1. Plano de zonificación urbana (parcelas, rayado de zonas protegidas). 2. Etiqueta de composición nutricional. 3. Testigo geológico. **4. Plan de estiba de un portacontenedores y su manifiesto de carga.** 5. Paneles de salidas ferroviarias. 6. Carta de colores de pintura. 7. Instrucciones de montaje de muebles.
El sorteo (`concept-seed`, seed: none (unavailable)) asignó el **4**. Sin página de decisión: lo aprueba el usuario a través de la sesión principal. Alternativa de reserva (la favorita propia): el plano de zonificación.

Veredicto de los rivales que repartió el sorteo (todos *declinados*) y lo que la dirección aprendió de cada uno:
- Muestrario tipográfico → **escala tipográfica estricta**: la jerarquía sale de 5 pasos de tamaño y del ancho variable, no de cajas.
- App de consumo cálida (tarjetas) → **color de acción en exclusiva**: el amarillo grúa solo aparece en lo que se puede pulsar.
- Página de léxico con láminas → **color en cuarentena**: los colores de categoría viven solo dentro de los gráficos y sus muestras; el resto de la interfaz es acero neutro.
- Muro de streaming → **foco que atenúa**: al señalar una categoría o un bloque, lo demás baja de intensidad.
- Mapa de metro → **contexto del recorrido**: las migas de pan conservan el camino entero al bajar de nivel.
- Horario de bolsillo → **estado como marca en celda fija**: riesgo y «se regenera» son marcas en una columna fija, nunca badges de colores.

## Contrato

THESIS — El disco es una carga que se puede medir y declarar. Cada GB está estibado en su categoría, se cuenta a simple vista y nada sale del barco sin manifiesto. Rechaza el panel por defecto de la categoría: fondo oscuro con un donut, tarjetas con sombra y un botón «Limpiar» gigante.

OWN-WORLD — Acero galvanizado como fondo (gris con un punto verde), riel lateral en verde casco de barco, un único amarillo grúa para la acción. Colores de categoría tomados de contenedores (cobalto, óxido corten, verde señal, rosa garanza, oliva, celeste, taupe, acero), siempre dentro de los gráficos. Zonas protegidas con rayado diagonal de carga precintada y un candado dibujado. Tablas tipo manifiesto: filetes finos, cifras tabulares alineadas a la derecha, cero sombras decorativas.

STORY — El usuario ve en un vistazo cuánto ocupa cada cosa, lee qué puede recuperar sin riesgo, entiende qué pierde con cada limpieza y confirma con la lista exacta de rutas delante. Termina confiando porque nada se esconde ni se toca sin preguntar.

FIRST VIEWPORT — Ventana de 1280×800: barra de título propia de 32 px; riel de 232 px a la izquierda con los discos (cada uno con su minibarra) y la navegación Resumen / Explorar / Limpieza; en el área principal, el nombre del disco y su estado arriba, y debajo la **barra de estiba** a todo el ancho (56 px) con escala en GB, y la leyenda en línea; debajo, el manifiesto de recomendaciones como tabla, con la suma de lo seleccionado y la acción principal «Revisar limpieza» anclada abajo a la derecha.

FORM — Plan de estiba / manifiesto de carga, candidato 4 de 7 en la lista propia. seed: none (unavailable).
Gesto propio: **la barra de estiba con costillas** — la barra por categorías lleva una costilla fina cada 10 GB (como la chapa corrugada de un contenedor), así que el tamaño se cuenta sin leer cifras; al pasar el ratón por un segmento o una fila, el resto se atenúa y la escala marca el tramo.

FINISH — unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Tipografía

- **Archivo** (Omnibus-Type, OFL 1.1), variable con ejes `wght` 100–900 y `wdth` 62–125, autoalojada en `design/fonts/Archivo-VF.ttf` con su `OFL.txt`. Una sola familia con dos voces: ancho normal (100) para texto y controles; ancho estrecho (75–82) y peso 600–700 para cifras, encabezados de tabla y la escala de la barra (la voz del manifiesto).
- Cifras siempre tabulares (`font-variant-numeric: tabular-nums`). Rutas en Archivo estrecho, sin monoespaciada de disfraz.
- Escala: 12 / 13 / 14 (cuerpo) / 18 / 26. Tracking mínimo -0,01 em en 26. Por qué no Segoe UI Variable: daría «nativa» pero anónima; Archivo es una grotesca de cartelería técnica que encaja con el mundo y conserva la sobriedad de Windows.

## Paleta (base; T26 la valida con `dataviz`)

| Rol | Claro | Oscuro |
|---|---|---|
| Fondo (acero) | `#E9ECEA` | `#121617` |
| Superficie | `#F7F8F6` | `#1A1F20` |
| Tinta / tinta 2 | `#161B1D` / `#4C5659` | `#E6EAE8` / `#A3ADAF` |
| Riel (verde casco) | `#173A33` | `#0E2723` |
| Acción (amarillo grúa) | `#F2B200` con tinta `#161B1D` | `#F5BE1F` con tinta `#121617` |
| Foco | anillo 2 px `#0B6BCB` + halo | `#6CB4FF` |
| Peligro (solo borrado definitivo) | `#B42318` | `#FF7A6B` |

Categorías (claro / oscuro): Sistema `#5E6E7A`/`#8C9BA6` · Aplicaciones `#2E6DB4`/`#6FA6E6` · Juegos `#C0472B`/`#EE7B5E` · Desarrollo `#1F8A70`/`#4CC4A3` · Cachés y temporales `#C2457A`/`#EC7FAE` · Documentos y medios `#7A9A3A`/`#A9C764` · Nube `#2B97BE`/`#6CCBEA` · Otros `#9A8A78`/`#BDAE9C` · Sistema y no contabilizado: acero rayado · Libre: canal vacío con filete. Sin morados ni azul-violeta; la distinción no depende solo del color (leyenda con nombre y cifra, rayado para lo protegido).

> **Ajuste de accesibilidad aprobado por el usuario el 2026-12-02 (T26).** La paleta base de categorías no pasaba
> el validador de `dataviz` (Sistema y Otros sin croma suficiente; pares casi iguales en oscuro). La paleta vigente
> de los gráficos es la de `design/dataviz.md` y `design/palette.json`: Sistema pasa de acero a naranja (el acero
> queda para «no contabilizado», con rayado), Otros de taupe a ocre, Juegos de óxido a rojo y Archivos personales
> de oliva a verde. Siguen sin morados, el amarillo grúa solo para acciones y el rayado de protegido.

## Movimiento

Una sola coreografía: al terminar un escaneo, la barra se **estiba** de izquierda a derecha (segmentos que crecen con `transform: scaleX`, 420 ms, `cubic-bezier(0.22, 1, 0.36, 1)`, 30 ms de desfase entre segmentos) y las costillas aparecen al final. Lo demás es respuesta inmediata: hover 120 ms, pulsación con `scale(0.98)` 80 ms, despliegue de una fila 180 ms con altura y opacidad, cambio de nivel del explorador 360 ms (la pieza elegida crece hasta ocupar la vista nueva; eran 240 ms hasta la 0.4). Diálogos: aparecen desde su escala 0,97 con opacidad, 160 ms; salen más rápido (120 ms). Nada rebota y nada anima en bucle salvo la franja de progreso del escaneo.
**Reducir animaciones**: sin crecimiento ni desplazamientos; solo fundidos de 80 ms o cambio directo; la franja de progreso pasa a un porcentaje que se actualiza sin desplazarse.

## Forma

Radios: 4 px en controles, 6 px en diálogos, 0 en la barra y los gráficos (la carga es rectangular). Separación por filetes de 1 px y por espacio, no por cajas con sombra. Una sombra real solo en diálogos y menús (desplazamiento 8 px, desenfoque 24 px). Iconos de trazo 1,5 px dibujados en SVG propio (candado, flecha, copiar, papelera), nunca emojis. Rejilla de 4 px; filas de tabla de 44 px (cómodas para ratón y táctil).

## Qué evitar (verificado en las maquetas)

Degradados morados o azul-violeta; rejillas de tarjetas iguales con sombra; emojis como iconos; Inter/Roboto/system-ui sin intención; glassmorphism; hero de texto gigante; badges de color por todas partes; radios enormes; ilustraciones genéricas; kicker o etiqueta encima de los títulos; número gigante con métricas de apoyo.

## Maquetas

`design/mockups/` — `resumen.html` (también `?estado=escaneo`), `explorar.html` (treemap y sunburst, navegable), `limpieza.html` (también `?estado=confirmar`). Tema con `?tema=claro|oscuro` (por defecto, el del sistema). Capturas en `design/screens/`.
Datos de ejemplo sintéticos, sin datos personales.

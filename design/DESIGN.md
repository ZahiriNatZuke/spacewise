---
name: spacewise
description: Analizador y limpiador de disco para Windows, con la estética de un plan de estiba y su manifiesto de carga.
colors:
  steel-bg: "#E9ECEA"
  surface: "#F7F8F6"
  surface-2: "#EFF1EF"
  track: "#DFE3E1"
  ink: "#161B1D"
  ink-2: "#4C5659"
  ink-3: "#5F696C"
  rule: "#D3D8D6"
  rule-strong: "#B9C0BD"
  hull-green: "#173A33"
  hull-ink: "#E4EFE9"
  hull-ink-2: "#A9C3BA"
  hull-hover: "#21473F"
  hull-active: "#2B5A50"
  crane-yellow: "#F2B200"
  crane-yellow-hover: "#FFC21A"
  crane-ink: "#161B1D"
  focus-blue: "#0B6BCB"
  danger-red: "#B42318"
  danger-ink: "#FFFFFF"
  status-ok: "#1B7A3A"
  status-warn: "#8A5A00"
  cat-games: "#EC4647"
  cat-apps: "#1F6DCA"
  cat-system: "#F47230"
  cat-dev: "#00B894"
  cat-other: "#AB8632"
  cat-cache: "#EE7FAC"
  cat-personal: "#008A17"
  cat-cloud: "#3398C2"
  unaccounted-steel: "#5E6A6E"
  free-stroke: "#788387"
typography:
  display:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "26px"
    fontWeight: 650
    lineHeight: 1.15
    letterSpacing: "-0.01em"
    fontVariation: "'wdth' 92"
  headline:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "18px"
    fontWeight: 650
    lineHeight: 1.3
    letterSpacing: "normal"
    fontVariation: "'wdth' 92"
  title:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: 1.45
    letterSpacing: "normal"
  body:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.45
    letterSpacing: "normal"
    fontVariation: "'wdth' 100"
  body-sm:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.45
    letterSpacing: "normal"
  label:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "12px"
    fontWeight: 600
    lineHeight: 1.4
    letterSpacing: "normal"
    fontVariation: "'wdth' 80"
    fontFeature: "'tnum'"
  figure:
    fontFamily: "Archivo, 'Segoe UI Variable Text', sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "normal"
    fontVariation: "'wdth' 82"
    fontFeature: "'tnum'"
rounded:
  none: "0"
  control: "4px"
  dialog: "6px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "24px"
  page: "32px"
components:
  button-primary:
    backgroundColor: "{colors.crane-yellow}"
    textColor: "{colors.crane-ink}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.control}"
    padding: "0 18px"
    height: "36px"
  button-primary-hover:
    backgroundColor: "{colors.crane-yellow-hover}"
  button-secondary:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.control}"
    padding: "0 14px"
    height: "32px"
  button-secondary-hover:
    backgroundColor: "{colors.surface-2}"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0 14px"
    height: "32px"
  button-danger:
    backgroundColor: "{colors.danger-red}"
    textColor: "{colors.danger-ink}"
    rounded: "{rounded.control}"
    padding: "0 18px"
    height: "36px"
  rail:
    backgroundColor: "{colors.hull-green}"
    textColor: "{colors.hull-ink}"
    width: "232px"
  titlebar:
    backgroundColor: "{colors.hull-green}"
    textColor: "{colors.hull-ink}"
    height: "32px"
  stow-bar:
    backgroundColor: "{colors.track}"
    rounded: "{rounded.none}"
    height: "56px"
  manifest-row:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    height: "44px"
    padding: "0 12px"
  manifest-head:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink-2}"
    typography: "{typography.label}"
    padding: "9px 12px"
  dialog:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.dialog}"
    width: "460px"
  dock:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink-2}"
    padding: "12px 32px"
---

# Design System: spacewise

Los valores de color de la cabecera son los del tema claro. El tema oscuro, con la misma estructura de claves, vive en `design/tokens.json` y en `design/.impeccable/design.json`. Este sistema se extrae del contrato aprobado (`design/direction.md`), de la paleta vigente de gráficos (`design/palette.json`, aprobada el 2026-12-02) y de las maquetas; la interfaz que lo aplica está en `src/`, al día con la 0.4.

## Overview

**Creative North Star: "El manifiesto de carga"**

El disco es una carga que se puede medir y declarar: cada GB va estibado en su categoría, se cuenta a simple vista y nada sale del barco sin manifiesto. La interfaz es una app de trabajo de Windows 11 (navegación y controles estándar) a la que el mundo del plan de estiba aporta solo cuatro cosas: la tipografía, la paleta, la densidad y un gesto propio, la barra de estiba con costillas.

El carácter es sobrio y técnico: acero galvanizado neutro de fondo, riel verde casco, un único amarillo grúa para la acción, tablas con filetes finos y cifras tabulares a la derecha. Es una superficie de operación, así que la densidad es media-alta (filas de 44 px, rejilla de 4 px) y la jerarquía sale del tamaño y del ancho de la letra, no de cajas.

Rechazo confirmado por el usuario: el panel por defecto de la categoría (fondo oscuro con un donut, tarjetas con sombra, botón «Limpiar» gigante).

**Key Characteristics:**
- Color en cuarentena: el color de categoría vive solo dentro de gráficos y sus muestras.
- Acción en amarillo grúa y nada más lleva ese amarillo.
- Cero sombras decorativas; la separación es filete de 1 px y espacio.
- Una sola familia tipográfica con dos voces (ancho normal y ancho estrecho).
- La distinción nunca depende solo del color: nombre, cifra, patrón o marca en cada caso.

## Colors

Acero neutro con un punto verde, verde casco para el marco, amarillo grúa para actuar, y una paleta categórica de ocho tonos de contenedor que solo aparece en gráficos.

### Primary
- **Amarillo grúa** (`crane-yellow`, #F2B200; oscuro #F5BE1F; hover #FFC21A / #FFCD45): fondo del botón primario, marca de la sección activa del riel y selección de texto. Solo en lo que se puede pulsar o está activo. Texto encima en `crane-ink` (#161B1D claro, #121617 oscuro).

### Secondary
- **Verde casco** (`hull-green`, #173A33; oscuro #0E2723): barra de título y riel lateral. Estados `hull-hover` (#21473F) y `hull-active` (#2B5A50); texto `hull-ink` y `hull-ink-2`.

### Neutral
- **Acero galvanizado** (`steel-bg`, #E9ECEA; oscuro #121617): fondo de la ventana.
- **Superficie** (`surface`, #F7F8F6; oscuro #1A1F20): tablas, diálogos, barra de acción y superficie de gráfico. `surface-2` (#EFF1EF) para cabeceras de tabla y hover de fila; `track` (#DFE3E1) para el canal de la barra.
- **Tinta** (`ink` #161B1D, `ink-2` #4C5659, `ink-3` #5F696C; oscuro #E6EAE8, #A3ADAF, #87918F): texto principal, secundario y terciario. Nunca texto con el color de una serie.
- **Filetes** (`rule` #D3D8D6, `rule-strong` #B9C0BD; oscuro #2C3436, #3D474A): separadores de 1 px.
- **Foco** (`focus-blue`, #0B6BCB; oscuro #6CB4FF): anillo de 2 px con 2 px de separación, siempre.
- **Peligro** (`danger-red`, #B42318; oscuro #FF7A6B): solo borrado definitivo y riesgo.

### Categorías de gráfico (paleta vigente, `design/palette.json`)
Orden fijo de slots; el color sigue a la categoría, no a su tamaño. Claro / oscuro: Juegos #EC4647 / #EB6263 · Aplicaciones #1F6DCA / #338CED · Sistema #F47230 / #E76624 · Desarrollo #00B894 / #00A888 · Otros (ocre) #AB8632 / #BD9536 · Temporales y cachés #EE7FAC / #E24D8B · Archivos personales #008A17 / #0AAC23 · Nube #3398C2 / #37A4D5. No categóricos: «Sistema y no contabilizado» es acero rayado (`unaccounted-steel`), «Libre» es canal vacío con filete (`free-stroke`), «Zona protegida» es rayado a 135° encima de la categoría. Tinta de etiqueta por slot en la tabla de `palette.json` (`labelInk`).

### Estado
Seguro `status-ok` (#1B7A3A; oscuro #4CC27A), Revisar `status-warn` (#8A5A00; oscuro #E3A63A), Riesgo `danger-red`. Siempre punto de color redondo más texto, en celda fija (el punto no se parece a una casilla marcable, que sí es interactiva); nunca solo color ni badge ni serie de gráfico. «Se regenera» usa el mismo punto: Sí en `status-ok`, No en `danger-red`. Protegido no lleva punto: candado gris.

### Named Rules
**The Crane Yellow Rule.** El amarillo grúa solo marca acción o selección activa. No entra en gráficos (Otros es ocre justamente para no parecerse al botón).
**The Quarantine Rule.** Los colores de categoría no salen de los gráficos, sus muestras y la fina marca de color de una fila del manifiesto. Cromo, botones y texto son acero neutro.
**The No Violet Rule.** Ni morados ni azul-violeta, ni degradados.

## Typography

**Display Font:** Archivo variable (OFL 1.1; ejes `wght` 100–900, `wdth` 62–125), autoalojada en `design/fonts/Archivo-VF.ttf`, con `Segoe UI Variable Text` y `sans-serif` de reserva.
**Body Font:** la misma, ancho 100.
**Label/Mono Font:** la misma, ancho estrecho; no hay monoespaciada.

**Character:** grotesca de cartelería técnica con dos voces: ancho normal para texto y controles, ancho estrecho (75–82) con peso 600–700 para cifras, cabeceras de tabla y escala de la barra, la voz del manifiesto.

### Hierarchy
- **Display** (650, 26px, 1.15, tracking -0.01em, ancho 92): título de pantalla (nombre del disco). Uno por pantalla.
- **Headline** (650, 18px, ancho 92): títulos de sección y de diálogo.
- **Title** (600, 14px): nombre de fila, de disco y de categoría.
- **Body** (400, 14px, 1.45): texto de interfaz y migas de pan.
- **Body small** (400–550, 13px): metadatos, botones, leyenda, textos de apoyo.
- **Label** (600, 12px, ancho 80, cifras tabulares): cabeceras de tabla, escala, etiquetas en segmentos, pie de diálogo.
- **Figure** (600–700, ancho 82, tabulares): tamaños y sumas; 14 a 16 px en filas y barra de acción.

Escala cerrada: 12 / 13 / 14 / 18 / 26.

### Named Rules
**The Tabular Rule.** Toda cifra lleva `font-variant-numeric: tabular-nums` y va alineada a la derecha en tablas. Las rutas van en Archivo estrecho, nunca en una monoespaciada de disfraz.
**The Five Steps Rule.** La jerarquía sale de los cinco tamaños y del ancho de la letra. No se crean tamaños intermedios.

## Layout

Ventana de escritorio, mínimo pensado a 1280×800: barra de título propia de 32 px; riel de 232 px a la izquierda (discos con minibarra de 6 px y navegación Resumen / Explorar / Limpieza); área principal a un solo flujo con márgenes laterales de 32 px. Orden vertical de Resumen: título y estado del disco, barra de estiba a todo el ancho, leyenda en línea, manifiesto de recomendaciones, y barra de acción anclada abajo con la suma de lo seleccionado y la acción principal.

Rejilla de 4 px. Espaciado usado: 4, 8, 12, 16, 24 y 32. Separación por filetes y espacio. Filas de tabla de 44 px. Las migas de pan conservan el recorrido entero al bajar de nivel en el explorador. Densidad uniforme: sin tarjetas iguales en rejilla.

## Elevation & Depth

Plano por defecto: la profundidad la dan la superficie sobre el acero, los filetes de 1 px y, en la barra de acción, un filete superior más fuerte. Una sola sombra real, solo para diálogos, menús y tooltip: `0 8px 24px rgba(16,24,22,0.18), 0 1px 3px rgba(16,24,22,0.12)` (oscuro: 0.5 y 0.4 de negro). El control segmentado puede llevar un hilo de sombra `0 1px 2px` para marcar la pieza activa. El telón del diálogo es `rgba(10,16,15,0.42)` (oscuro `rgba(0,0,0,0.6)`).

### Named Rules
**The Flat Cargo Rule.** Los gráficos y la barra no llevan sombra, degradado ni desenfoque. Una sombra aparece solo en lo que flota sobre la interfaz.

## Shapes

La carga es rectangular: radio 0 en la barra, segmentos, anillos y mosaico. Radio 4 px en controles y 6 px en diálogos; la casilla marcable usa 3 px. Gráficos separados por filete de 2 px de color superficie. Iconos de trazo 1,5 px, 16 px, en SVG propio con extremos redondeados (candado, flecha, copiar, papelera, check, triángulo, octógono); nunca emojis ni fuentes de iconos. Las zonas protegidas llevan rayado diagonal a 135° y un candado dibujado.

## Components

### Buttons
- **Shape:** esquina suave de 4 px.
- **Primary:** amarillo grúa, 36 px de alto, relleno horizontal de 18 px, peso 650. Solo uno por vista («Revisar limpieza»).
- **Secondary:** superficie con filete fuerte, 32 px, peso 550. **Ghost:** sin fondo ni borde, hover en `surface-2`. **Danger:** rojo, 36 px, solo para borrado definitivo. **Small:** 26 px, 12 px de texto.
- **Hover / Focus / Active:** fondo en 120 ms; pulsación `scale(0.98)` en 80 ms; foco con el anillo azul global. Deshabilitado al 45 % sin interacción.

### Barra de estiba (signature)
56 px de alto a todo el ancho, radio 0, segmentos por orden de slot, luego no contabilizado, luego libre. Una costilla de 1 px en tinta 2 al 35 % cada 10 GB, escala de 12 px debajo. Segmento mínimo de 4 px; etiqueta dentro solo si mide 96 px o más. Al señalar un segmento, fila o entrada de leyenda, el resto baja al 35 % de opacidad. La leyenda (10 entradas, muestra de 12×12, nombre, tamaño y porcentaje) está siempre presente; cada entrada es enfocable y existe vista de tabla equivalente.

### Manifiesto (tabla)
Filete exterior de 1 px, filas de 44 px, cabecera en `surface-2` con etiquetas de 12 px en versalitas de ancho estrecho, cifras a la derecha, marca de categoría de 4×22 px a la izquierda del nombre, estado en celda fija con punto de color y texto. El atenuado de las filas no resaltadas va en el contenido de las celdas, no en la fila: una opacidad en la fila la pinta encima de sus vecinas y el puntero rebota entre las dos en el borde compartido. Hover de fila en `surface-2`. Las filas protegidas van en tinta 2 con rayado y sin menú de acciones.

### Riel y barra de título
Verde casco; elementos de 7 px de relleno y 4 px de radio; el activo en `hull-active` con una marca vertical amarilla de 3×16 px. Cada disco: nombre, tamaño y minibarra de 6 px de un solo color (usado frente a libre; el reparto por categorías se ve en Resumen, que tiene la leyenda). Controles de ventana estándar de Windows (el cierre se pone rojo `#C42B1C` al pasar el ratón).

### Diálogo de confirmación
460 px, superficie con filete fuerte y radio 6 px, cabecera, cuerpo con la lista exacta de rutas, casilla de acuerdo, pie en `surface-2` con el paso y los botones. Entra desde escala 0,97 y opacidad en 160 ms; sale en 120 ms.

### Control segmentado, casilla y migas
Segmentado: pista `track`, botón activo en superficie. Casilla de 18 px con trazo de 1,5 px y marca en tinta. Migas: botones de 14 px, el último en tinta y peso 650, separados por una flecha de 12 px.

### Movimiento
Una sola coreografía: al terminar un escaneo la barra se estiba de izquierda a derecha (`scaleX`, 420 ms, `cubic-bezier(0.22, 1, 0.36, 1)`, 30 ms de desfase por segmento, costillas al final). Hover 120 ms, pulsación 80 ms, despliegue de fila 180 ms, cambio de nivel del explorador 360 ms. Nada rebota y nada anima en bucle salvo la franja de progreso del escaneo. Con reducir animaciones: fundidos de 80 ms o cambio directo, sin desplazamientos. Detalles y tokens de duración en el sidecar.

## Do's and Don'ts

### Do:
- **Do** usar el amarillo grúa solo en la acción principal y en la marca de sección activa.
- **Do** mantener el orden de slots de categoría y no repintar si falta una categoría; una categoría sin nada no sale en la leyenda.
- **Do** mostrar siempre nombre y cifra en la leyenda, y marca más texto para el estado.
- **Do** repartir el color de una carpeta por sus subcarpetas (corrección aprobada): una carpeta mixta se divide en sus hijos.
- **Do** mostrar al menos 3 niveles bajo la raíz visible en anillos y mosaico, agrupando lo pequeño en «N más» (corrección aprobada).
- **Do** respetar `prefers-reduced-motion` y `forced-colors` (patrones por categoría).
- **Do** dar a todo lo interactivo un anillo de foco de 2 px con diana mínima de 24×24 px.

### Don't:
- **Don't** meter colores de categoría en cromo, botones ni texto.
- **Don't** usar morados, azul-violeta, degradados, glassmorphism ni radios grandes.
- **Don't** poner sombras en tarjetas, barra o gráficos; ni rejillas de tarjetas iguales.
- **Don't** usar emojis ni fuentes de iconos.
- **Do** mezclar cada pieza del mapa hacia el fondo según su nivel y su puesto entre hermanos, sin cambiar el tono de la categoría (0.4, `dataviz.md` §4).
- **Don't** pintar el texto con el color de una serie.
- **Don't** crear tamaños de letra fuera de la escala 12 / 13 / 14 / 18 / 26.
- **Don't** usar color como único portador de significado.

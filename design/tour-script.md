# Guion del recorrido (0.7)

Reglas:

- **Un foco por clic.** Si una tarea pide tres clics, son tres pasos, cada uno con su elemento y su mensaje.
- El elemento se marca con `data-tour="<ancla>"` en el componente; nunca se busca por clase ni por texto.
- «Pulsa» = el paso avanza al pulsar el elemento de verdad. «Siguiente» hace ese mismo clic, para quien use el teclado.
- «Mira» = solo se explica; se avanza con «Siguiente» y el elemento no reacciona.
- Todo corre sobre **datos de ejemplo**, con un rótulo fijo que lo dice. No se lee ni se toca ningún disco. Al acabar o
  saltarlo se vuelve a la app real, a la pantalla de partida.
- Cada funcionalidad se puede ver suelta desde su tema de la ayuda («Enséñamelo»); el recorrido completo las encadena. El
  globo dice la funcionalidad y el paso («Limpieza · 3 de 8»), y deja saltar a la siguiente funcionalidad.

Estado inicial: cada funcionalidad arranca con el ejemplo recién montado. 1 y 2, sin analizar (la 2, con C: elegido); de la 3
a la 9, con C: ya analizado. Así se puede ver suelta, y lo hecho en una no cambia la siguiente.

| Funcionalidad | Paso | Foco (ancla) | Acción | Qué explica |
| --- | --- | --- | --- | --- |
| 1. Discos | 1.1 | El disco C: de la barra (`drive`) | Pulsa | Aquí eliges el disco; la barra dice cuánto está usado |
| 2. Analizar | 2.1 | «Analizar ahora» (`scan`) | Pulsa | Lee qué hay. No borra nada |
| | 2.2 | Flecha junto al botón (`scan-menu`) | Mira | Analizar como administrador, para ver más |
| 3. Resumen | 3.1 | Barra de colores (`summary-bar`) | Mira | En qué se va el espacio |
| | 3.2 | Un tipo de la leyenda (`summary-legend`) | Mira | Pulsar un tipo lleva al mapa |
| | 3.3 | Tarjeta «Se podrían liberar» (`summary-free`) | Mira | Cuánto se puede recuperar |
| 4. Explorar | 4.1 | «Explorar» en la barra (`nav-explorer`) | Pulsa | El mapa del disco |
| | 4.2 | La pieza más grande (`map-block`) | Pulsa | Cuanto más grande, más ocupa. Un clic la elige |
| | 4.3 | «Entrar» en el panel (`map-enter`) | Pulsa | Abre la carpeta; doble clic hace lo mismo |
| | 4.4 | «Subir un nivel» (`map-up`) | Pulsa | Para volver |
| 5. Limpieza | 5.1 | «Limpieza» en la barra (`nav-cleanup`) | Pulsa | Aquí se elige qué quitar |
| | 5.2 | Casilla de la primera fila (`clean-check`) | Mira | Lo marcado es lo que se limpiará |
| | 5.3 | Flecha de esa fila (`clean-open`) | Pulsa | Enseña las carpetas exactas |
| | 5.4 | «Continuar» (`clean-next`) | Pulsa | Pasa a la lista final; todavía no borra nada |
| | 5.5 | «Detalles» de la primera fila (`clean-details`) | Pulsa | Más opciones de esa limpieza |
| | 5.6 | «Simular sin borrar» (`clean-simulate`) | Mira | Para probar antes |
| | 5.7 | «Limpiar…» (`clean-go`) | Pulsa | Solo este botón limpia. Ahora es un ejemplo |
| | 5.8 | «Vaciar la Papelera…» (`clean-bin`) | Mira | El espacio se gana al vaciarla; hasta entonces se puede recuperar |
| 6. Duplicados | 6.1 | «Duplicados» en la barra (`nav-duplicates`) | Pulsa | Archivos repetidos |
| | 6.2 | «Buscar» (`dup-search`) | Pulsa | Compara el contenido, no el nombre |
| | 6.3 | El primer grupo (`dup-group`) | Pulsa | Dónde está cada copia |
| | 6.4 | Casilla de una copia (`dup-check`) | Pulsa | Siempre queda al menos una |
| | 6.5 | «Enviar las elegidas…» (`dup-send`) | Mira | Van a la Papelera, con confirmación |
| 7. Limpieza programada | 7.1 | «Limpieza» en la barra (`nav-cleanup`) | Pulsa | Se configura desde Limpieza |
| | 7.2 | «Programar…» (`schedule`) | Pulsa | Para que se haga sola |
| | 7.3 | «Nueva tarea» (`schedule-new`) | Pulsa | Día, hora y disco |
| | 7.4 | Modo de la tarea (`schedule-mode`) | Mira | Solo avisar, o limpiar |
| 8. Historial | 8.1 | «Historial» en la barra (`nav-history`) | Pulsa | Todo lo que se limpió |
| | 8.2 | Una columna del gráfico (`history-run`) | Pulsa | Detalle de esa limpieza |
| | 8.3 | «Abrir la Papelera» de una fila (`history-bin`) | Mira | Para recuperar algo |
| 9. Ajustes y ayuda | 9.1 | «Ajustes» en la barra (`nav-settings`) | Pulsa | Idioma, tema y qué no se toca |
| | 9.2 | Carpetas que no se tocan (`settings-keep`) | Mira | Lo que pongas ahí queda fuera |
| | 9.3 | «?» (`help`) | Mira | La ayuda y este recorrido, siempre aquí, o con F1 |

Colocación: el mensaje no tapa su elemento ni sale de la ventana. Si el elemento no está a la vista, se desplaza el panel
antes de enfocarlo. Si la ventana cambia de tamaño, foco y mensaje se recolocan.

Se comprueba, para cada paso y en los cinco idiomas: foco igual al recuadro del elemento, mensaje entero dentro de la
ventana y sin tapar el elemento. Tamaños: 683x384, 911x512, 960x640, 1100x720, 1366x768, 1920x1080, 2560x1440 y 3440x1440,
más los cambios ventana → maximizada → pantalla completa con un paso abierto. Lo mismo para el panel de ayuda.

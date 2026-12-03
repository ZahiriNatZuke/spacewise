# Comprobación visual contra las maquetas, v0.1.0 (preparación)

Hecha el 2026-12-03 hacia las 12:00 (hora de Uruguay), contra el SIMULADOR (vite + cliente simulado, 1280x800,
español, claro y oscuro). La pasada contra la app instalada con la versión nueva queda pendiente: se lanza con
un solo comando (abajo). No se tocó código de la app.

## Cómo ejecutarlo

- App instalada (capturas reales de la ventana, D: como disco): `node e2e/installed/visual.mjs`
  (falla si Spacewise ya está abierta; al terminar cierra la app que lanzó).
- Simulador: `pnpm exec vite --port 5199 --strictPort --bypass-lock` y `node e2e/installed/visual.mjs --sim=http://localhost:5199`.
- Validar sin lanzar nada: `node e2e/installed/visual.mjs --dry`.
- Salida: `test-results/visual/<real|sim>-NN-<pantalla>-<claro|oscuro>.png` y `report-<modo>.json` (no se versiona).
- No cubre aún: splash (usar la prueba de arranque de `run-v2.mjs`) ni pantalla de resultado (exige borrar de verdad).

## Inventario: pantalla, maqueta, estado necesario

| Pantalla | Maqueta (`design/screens/`) | Estado del sistema | Captura simulador |
|---|---|---|---|
| Resumen sin analizar | no hay PNG propio (`resumen.html`, estado sin datos) | disco sin análisis previo | `sim-01-resumen-sin-analizar-{claro,oscuro}` |
| Escaneo en vivo | `resumen-escaneo-{claro,oscuro}.png` | análisis en curso con datos de progreso | `sim-02-…` (claro) / `sim-11-…` (oscuro) |
| Resumen analizado | `resumen-{claro,oscuro}.png` | disco analizado | `sim-03-…` / `sim-12-…` |
| Explorar mosaico | `explorar-raiz-mosaico-*.png` (`explorar-*.png` con selección) | analizado | `sim-04-…` / `sim-13-…` |
| Explorar anillos | `explorar-raiz-anillos-*.png` | analizado | `sim-05-…` / `sim-14-…` |
| Limpieza (lista) | `limpieza-{claro,oscuro}.png` | analizado, con candidatos | `sim-06-…` / `sim-15-…` |
| Revisar limpieza | `limpieza-confirmar-*.png` | candidatos marcados | `sim-07-…` / `sim-16-…` |
| Historial | sin maqueta | al menos una limpieza | `sim-08-…` / `sim-17-…` |
| Ajustes | sin maqueta | cualquiera | `sim-09-…` / `sim-18-…` |
| Resultado | sin maqueta propia | tras limpiar (borra de verdad) | no capturada |
| Splash | sin maqueta | arranque en frío | no capturada |

Aceptado en la auditoría anterior y NO se repite: leyenda del Resumen en 3 filas, sin «Primer análisis de esta
unidad» (maqueta de escaneo), leyenda bajo el mapa de Explorar (X14), zonas protegidas (X15).

## Diferencias nuevas

| N.º | Pantalla | Diferencia | Gravedad | Cómo reproducirla |
|---|---|---|---|---|
| 1 | Escaneo en vivo (riel) | La unidad que se escanea muestra una barra amarilla indeterminada y «Escaneando…» sin porcentaje ni reloj propio; la maqueta lleva «Escaneando… 64 %» con barra de progreso y tiempo. En el simulador el reloj del riel marca 0:00 aunque el progreso diga 0:41. Otro agente lo está arreglando. | menor | `sim-02`; escanear D: con `?holdscan=1` |
| 2 | Escaneo en vivo | Con el progreso a 0 la tabla dice «Esperando los primeros resultados…» y la barra es gris con rayas; sin progreso real no se ve el degradado por categorías hasta que llegan datos. Comprobar con la app real en cuanto llegue la primera lectura. | menor | `sim-02` antes de emitir progreso |
| 3 | Revisar limpieza | El subtítulo dice «D:» y el riel «Datos (D:)»; la maqueta usa el nombre completo «Windows (C:)». | menor | `sim-07` |
| 4 | Pie del riel | Texto distinto: app «Solo se conecta a internet para buscar actualizaciones. Nada de tu disco sale de este equipo.»; maqueta «Sin conexión a internet. Nada sale de este equipo.». Parece intencionado (la app comprueba actualizaciones); confirmar con el dueño. | menor | cualquier pantalla |
| 5 | Todas | El fondo del contenido en claro es casi blanco (#f7f7f6); en las maquetas es un gris algo más oscuro (#ebeced). También la rejilla de contenido empieza 8 px más a la izquierda (x=256 contra 264). | menor | comparar `sim-03` con `design/screens/resumen-claro.png` |
| 6 | Resumen sin analizar | La barra del disco sin analizar es un rayado gris a todo el ancho y el texto «431 GB usados de 931 GB» pesa igual que en el analizado; no hay maqueta, pero conviene aprobar el estado. Hay un hueco grande bajo el botón. | menor | `sim-01` |
| 7 | Limpieza (lista) | El aviso de Steam («No encontré tu biblioteca de Steam…») es una franja que desplaza la tabla, sin equivalente en la maqueta (pendiente: categoría de Steam). | menor | `sim-06` |
| 8 | Explorar | El simulador enseña el árbol de C: aunque el riel marque D:; es un artefacto del simulador, pero hay que verificarlo en la app real (D: debe mostrar `D:\`). | bloquea si se repite en la real | `sim-04` |

No se detectaron diferencias que bloqueen en el simulador; la verificación que de verdad decide (icono, pulso del
botón, botón centrado, Resumen sin analizar con otro escaneo en curso, Steam, escaneo real de D:) exige la
versión instalada.
Esas comprobaciones quedan para la pasada real: icono de la barra de tareas y de la ventana, pulso/animación del
botón de escanear, botón centrado en el estado sin analizar, estado de otra unidad mientras una escanea,
categoría de Steam con datos reales.

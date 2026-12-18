# Review: Spacewise 0.4.2

## Review level

- Level: standard
- Judges: result-reviewer-a (REQ-001 a 015), result-reviewer-b (REQ-016 a 023), los dos con contexto limpio; cada uno vio su parte, no el diff entero dos veces
- Security reviewer: yes — personal-security-reviewer sobre salida en vivo, límites, análisis por disco y registro; sin hallazgos
- Verdict: conforms

## Primera revisión

Revisión independiente con contexto limpio (2026-12-17) sobre el diff completo. Cinco hallazgos, todos corregidos:

| Gravedad | Hallazgo | Arreglo |
| --- | --- | --- |
| alta | «Reintentar» la limpieza de un disco mirando otro se rechazaba con un motivo falso | `require_live` acepta el análisis vivo apartado y lo pone como actual; prueba en `cleanup-flow.test.tsx` y `tests/saved.rs` |
| alta | Una exclusión guardada mirando otro disco no avisaba a la ventana: «Reintentar» seguía con ids viejos | Un aviso por cada análisis cambiado y los planes anulados; prueba en los mismos ficheros |
| baja | La barra lateral no descontaba lo limpiado tras abrir el guardado de otro disco | Se compara con el análisis que se mira |
| baja | El Historial solo enlazaba al mapa el disco actual | Se enlazan todos los que hay en memoria |
| baja | El tope de 2 h igualaba el de la tarea programada | 90 min en el CLI sin atender |

Límite conocido: los análisis apartados ocupan como mucho 768 MB; uno más grande se vuelve a abrir desde el disco
y entonces hay que analizar otra vez para limpiar.

## Segunda revisión: pantallas nuevas

Revisión independiente con contexto limpio (2026-12-17) de REQ-016 a REQ-023. Cinco hallazgos, todos corregidos con su prueba:

| Gravedad | Hallazgo | Arreglo |
| --- | --- | --- |
| alta | El Historial daba por liberado el tamaño previo, no lo medido; una herramienta parada tras liberar espacio salía como no limpiada | Se lee `disk_freed` con el mismo criterio que el resultado; `history.test.tsx` |
| media | El índice de Ajustes podía marcar otro grupo en ventanas altas | Se guarda la posición del panel que se desplaza; e2e `wide` a 1000 px de alto |
| media | El detalle callaba lo que quedó en una carpeta limpiada en parte | Dice cuántos elementos no se limpiaron; `history.test.tsx` |
| media | Con contraste alto de Windows no se veían las barras del Historial | Colores del sistema; e2e `wide` con contraste forzado |
| baja | El gráfico decía «20 limpiezas» habiendo más sin cargar | Dice que son las más recientes |

Encontrado también en las pruebas finales: al cambiar de pantalla se conservaba el desplazamiento de la anterior, y guardar
con Enter una hora como «830» no valía. Los dos corregidos, con prueba.

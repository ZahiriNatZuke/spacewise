# Crítica de UX de Spacewise 0.3.1

Fecha: 2026-12-13. Base: 17 capturas de la app real (ventana de 1100×720, tema oscuro, español) y lectura del
código. La app no se abrió. Las rutas personales se han sustituido por nombres genéricos.

**Cómo leer la evidencia.** «Captura» es algo visto en la imagen. «Código» es algo leído en el código y **no
reproducido en la app**: conviene confirmarlo con una prueba antes de corregirlo.

**Sin captura, y por tanto juzgado solo por código o sin juzgar:** tema claro, resultado de una limpieza, diálogos
de Windows, duplicados, formulario de tareas programadas, grupo de administrador, unidad de nube y primer arranque.
La captura 07 no muestra el hover del mosaico.

## Veredicto

La app mide muy bien y pregunta muy mal. Analiza casi un millón de archivos en 5 segundos y la barra de estiba se
entiende de un vistazo. Pero al pasar de «ver» a «limpiar» traslada al usuario su propio trabajo interno: hashes,
tablas de versiones, métodos y destinos. El usuario no decide «qué me sobra», decide si el programa puede fiarse de
sus piezas.

Dos ideas resumen lo que hay que cambiar:

1. **La seguridad debe ser trabajo de la app, no lectura obligatoria.** Se comprueba todo y se enseña solo lo que
   cambia una decisión.
2. **La promesa y el resultado deben coincidir.** Hoy dice «Se liberarán 120,1 GB» y el disco gana 8,4 GB.

**Especificidad del diseño: alta en Resumen, baja en el resto.** La barra con costillas, el riel verde y el tono de
manifiesto son propios y se conservan. La revisión y Ajustes podrían ser de cualquier otro programa. El manifiesto
inspiró la lista, pero en la revisión acabó copiándose también su burocracia.

**Lo que funciona y no se toca:**

- La barra de estiba, con escala en GB y leyenda con cifras.
- El análisis en vivo: porcentaje, tiempo, archivos, «lo más grande hasta ahora» y cancelar siempre a mano.
- El fondo de seguridad: Papelera por defecto, zonas protegidas visibles y diálogo de Windows con «Cancelar» por
  defecto.

## 1. Pantalla a pantalla

| Captura | Problema principal |
|---|---|
| 01 Inicio | El botón amarillo lleva a mirar un mapa viejo; quien llega con el disco lleno necesita «Volver a analizar», que es el secundario. |
| 02 Disco guardado | Enseña la barra, pero no cuánto se puede recuperar, que es lo que decide si vale la pena seguir. |
| 03 Analizando | La mejor pantalla; solo sobra la ruta que se está leyendo, cortada y parpadeando. |
| 04 Resumen | Son dos pantallas en una: informe arriba y formulario de limpieza abajo, con la lista cortada en la cuarta fila. |
| 05 Resumen, abajo | Más de una docena de filas protegidas sin ninguna acción, casi todas `.git`, ocupan la pantalla entera. |
| 06 Mosaico | Hay bloques grandes sin nombre; para saber qué son hay que pasar el ratón uno a uno. |
| 07 Mosaico, hover | Sin evidencia útil: la captura es igual que la 06. |
| 08 Anillos | Gris, rayado, candado y hueco dicen cuatro cosas distintas y la leyenda no explica ninguna. |
| 09 Anillos, hover | El detalle aparece lejos del puntero, y el centro sigue mostrando el total del disco. |
| 10 Anillos, dentro | Casi todo es del mismo ocre; «Otros» es gris en el gráfico y ocre en el panel. |
| 11 Limpieza | Es la misma lista del Resumen en otro orden, sin título visible, sin disco y con el botón apagado sin explicación. |
| 12 Selección | «Elegir todas» marca también 103,6 GB que no se regeneran, sin ninguna señal. |
| 13 Revisión | La acción queda bloqueada por algo que está fuera de la vista, y la cifra principal no es la que se libera. |
| 14 Revisión, abajo | Rutas de ejecutables y códigos SHA-256 a la vista, y un comando para copiar que no funciona tal cual. |
| 15 Historial | Responde «cómo ha ido el disco» antes que «qué limpié y dónde está». |
| 16 Ajustes | Diez apartados seguidos sin índice; los de uso diario y los de experto pesan igual. |
| 17 Ajustes, abajo | Dos botones rojos llenos para tareas menores, y la limpieza programada escondida al final. |

## 2. Recorrido de las tareas

Los recuentos de palabras son aproximados, hechos a ojo sobre las capturas.

### Liberar espacio

Caso de las capturas: abrir con un análisis guardado, elegir, limpiar y ganar el espacio de verdad.

| Paso | Qué ve | Qué decide | Carga |
|---|---|---|---|
| 1. Resumen guardado | Barra, leyenda y dos párrafos | Explorar, volver a analizar o analizar como administrador | 3 acciones, unas 90 palabras |
| 2. Análisis | Progreso | Nada | 5 segundos en D: |
| 3. Resumen con lista | Barra, 9 categorías y tabla | Qué marcar entre 9 filas con tamaño, riesgo, regeneración y detalle | 9 decisiones, unas 150 palabras |
| 4. Revisión | 4 tarjetas, panel y guía manual | Otra vez qué incluir; aprobar herramienta; simular o limpiar | 7 o más controles, unas 250 palabras |
| 5. Diálogo de Windows | Motivo, ruta y SHA-256 | Si se fía de una herramienta que no puede evaluar | 1 decisión sin información útil |
| 6. Resultado | Liberado, destinos y filas | Volver o vaciar la Papelera | 3 acciones |
| 7. Vaciar | Diálogo de la app y después el de Windows | Confirmar dos veces | 2 decisiones |

**Total: 4 pantallas, 3 diálogos y al menos 9 clics.** Se atasca en tres sitios:

- **En el paso 3:** todas las filas dicen «Revisar», así que el riesgo no ayuda a elegir.
- **En el paso 4:** una sola herramienta sin aprobar bloquea 111,8 GB que no dependen de ella.
- **En el paso 6:** la persona cree que terminó, pero el espacio sigue ocupado.

### Saber qué ocupa

| Situación | Pantallas | Decisiones | Dónde se atasca |
|---|---|---|---|
| Vista general | 1 | 0 | No se atasca: es lo mejor de la app |
| Abrir el mapa desde la navegación, con análisis guardado | 2 | 1 | Hay que pulsar un segundo «Explorar» tras leer sobre la memoria de la app |
| Bajar a una carpeta | 1 por nivel | 1 | Bloques sin nombre; un clic entra y no se puede solo señalar |
| Actuar sobre lo encontrado | 2 o más | 2 | El panel cambia de elemento por el camino; después hay que ir a Limpieza |

### Volver otro día

| Pregunta del usuario | Respuesta actual |
|---|---|
| ¿Cómo está mi disco ahora? | La barra es del último análisis y el espacio libre del riel es de ahora. En la captura 01, C: tiene 162,8 GB libres en el riel y 159,6 GB en la barra. |
| ¿Qué ha crecido? | Está en Historial, con rutas de Windows mezcladas con las suyas y sin enlace para verlas en el mapa. |
| ¿Qué puedo limpiar hoy? | Nada hasta volver a analizar. «Limpieza» sin análisis cargado solo muestra un texto, sin botón (código). |
| ¿Sigue ocupando lo que limpié? | No se dice fuera de la pantalla de resultado, que ya no vuelve. |

**Total: 2 pantallas y 2 decisiones antes de poder actuar**, aunque analizar tarda segundos.

### Carga cognitiva

Fallan 6 de 8 puntos: **carga alta**.

| Punto | Resultado |
|---|---|
| Un solo foco | Falla: Resumen es informe y formulario a la vez |
| Grupos de 4 o menos | Falla: 9 categorías y tabla sin grupos |
| Agrupación visual | Cumple |
| Jerarquía visual | Cumple en Resumen y análisis |
| Una cosa cada vez | Falla: la revisión pide elegir, autorizar y confirmar juntos |
| Opciones mínimas | Falla: 9 casillas sin recomendación en D: |
| Memoria | Falla: 9 limpiezas pasan a ser 4 y hay que cuadrarlo de cabeza |
| Detalle progresivo | Falla: comandos y SHA-256 a la vista |

**Recorrido emocional.** El pico es bueno: la barra que se llena. El valle llega justo antes de borrar, cuando la
persona está más insegura y recibe «versión desconocida», «escribible por tu usuario» y un código de 64 letras. El
final es flojo: un «Liberado» que no cuenta la Papelera. Se recuerda el susto, no el alivio.

## 3. Heurísticas de Nielsen

| # | Heurística | Nota | Evidencia |
|---|---|---|---|
| 1 | Estado visible | 3 | Análisis excelente. Falla al decir cuánto se gana y al mezclar datos de ahora con guardados. |
| 2 | Lenguaje del usuario | 2 | «Papelera» y «se regenera» se entienden; «GGUF», «SHA-256» y «tabla de versiones conocidas» no. |
| 3 | Control y libertad | 3 | Cancelar, volver y Papelera. Falta recuperar lo enviado desde la propia app. |
| 4 | Coherencia | 1 | Dos listas distintas para lo mismo, 9 limpiezas que pasan a 4, «escaneo» y «análisis», y el rojo usado para cachés. |
| 5 | Prevención de errores | 2 | Motor muy prudente, pero «Elegir todas» incluye lo irrecuperable y hay un fallo de destinos al desmarcar. |
| 6 | Reconocer, no recordar | 2 | Leyendas con cifras, pero bloques sin nombre y rayas sin explicar. |
| 7 | Flexibilidad | 2 | Teclado completo en el mapa. No hay camino corto para limpiar lo seguro. |
| 8 | Diseño sobrio | 1 | Revisión, filas `.git` y textos de ayuda compiten con la decisión. |
| 9 | Recuperarse de errores | 2 | Los motivos existen, pero son técnicos y rara vez dicen qué hacer. |
| 10 | Ayuda | 2 | Hay texto en casi todo, demasiado y no siempre en el momento. |
| | **Total** | **20/40** | **Aceptable, en el límite inferior: la base es buena y el camino principal necesita rehacerse.** |

## 4. Hallazgos por gravedad

P0: impide terminar la tarea o puede borrar algo distinto de lo elegido. P1: confusión seria. P2: molestia con
salida. P3: pulido.

### P0

**1. «Para siempre» y las aprobaciones pueden cambiar de elemento al desmarcar una tarjeta**
- **Pantalla:** Revisión (código, sin reproducir en la app).
- **Qué pasa:** los elementos del plan se identifican por su posición (`crates/cleaner/src/plan.rs:123`). Al desmarcar
  una tarjeta se crea un plan nuevo con otras posiciones, pero las tarjetas y las marcas de «Para siempre» siguen con
  las antiguas (`src/features/cleanup/ReviewScreen.tsx`, líneas 160, 170 y 246-275). Las aprobaciones se borran en
  pantalla y el botón «Aprobar» envía una posición vieja.
- **Por qué duele:** la marca puede caer en otra limpieza que también admita borrado definitivo, o la aprobación puede
  ser rechazada sin salida. Los dos diálogos finales lo frenan en parte: el primero lista los elementos, el de Windows
  solo da cantidad y tamaño.
- **Arreglo:** guardar destinos y aprobaciones por `candidate_id` y traducirlos al plan vigente. Añadir una prueba:
  marcar «Para siempre» en la segunda tarjeta, desmarcar la primera y comprobar el destino. **Es un fallo, no un
  rediseño: debería corregirse antes que el resto.**

**2. Una herramienta sin aprobar bloquea toda la limpieza**
- **Pantalla:** 13 y 14.
- **Qué pasa:** el botón se apaga aunque 111,8 de los 120,1 GB no dependan de ninguna herramienta. Lo que hay que
  aprobar está varias pantallas más abajo.
- **Por qué duele:** quien no entiende «versión desconocida» abandona, o aprueba sin leer para poder seguir. Las dos
  salidas son malas, y la segunda vacía de sentido la medida de seguridad.
- **Arreglo:** lo pendiente queda fuera de la limpieza, con su propio botón «Dar permiso…». El resto sigue adelante.

**3. La cifra principal promete un espacio que no se gana**
- **Pantalla:** 13, 14 y resultado.
- **Qué pasa:** dice «Se liberarán 120,1 GB», pero debajo se lee que D: pasará a 301,5 GB libres, es decir, 8,4 GB más.
  Además esos 8,4 GB cuentan el almacén de paquetes entero, aunque el propio texto avisa de que solo se libera la parte
  sin usar. Al terminar, «Liberado» excluye la Papelera.
- **Por qué duele:** quien llega con el disco lleno termina con el disco casi igual de lleno y cree que la app falló.
- **Arreglo:** separar siempre «Va a la Papelera: 111,8 GB» de «Libre al terminar: hasta 8,4 GB». Al acabar, ofrecer
  «Vaciar la Papelera…» como paso siguiente visible, explicando que el espacio se gana ahí.

### P1

**4. «Ver la lista completa» no enseña la lista completa**
- **Pantalla:** 13 (código: `ReviewScreen.tsx`, líneas 295-307 y 655-684).
- **Qué pasa:** promete «y 16.559 archivos más», pero el diálogo repite las mismas carpetas que ya estaban a la vista.
  La cifra resta carpetas a archivos, dos cosas distintas.
- **Por qué duele:** rompe la promesa central del producto: ver exactamente qué se borra.
- **Arreglo:** escribir «16.561 archivos en 2 carpetas» y abrir una lista real por carpetas, por tramos y con buscador.
  Si no se puede listar, el enlace debe decir «Ver carpetas».

**5. «Elegir todas» mete en el mismo saco lo regenerable y lo irrepetible**
- **Pantalla:** 12.
- **Qué pasa:** un clic marca 103,6 GB de modelos y grabaciones que no se regeneran. El pie solo dice «todo va a la
  Papelera».
- **Por qué duele:** son recuerdos o descargas de horas; el aviso llega una pantalla después.
- **Arreglo:** quitar la casilla global y poner una por grupo. La de «Se vuelve a crear solo» existe; el grupo «Míralo
  antes» se marca fila a fila.

**6. Hay dos listas de limpieza que no se hablan**
- **Pantalla:** 04 y 11 (código: `CleanupView.tsx`, líneas 192-210).
- **Qué pasa:** Resumen y Limpieza enseñan las mismas filas con distinto orden y controles. Lo marcado en Resumen no
  aparece marcado si se entra por «Limpieza» en el menú. Al revisar, «9 limpiezas» se convierten en «4 limpiezas».
- **Por qué duele:** la persona pierde su trabajo o duda de cuál de las dos listas vale.
- **Arreglo:** una sola lista, en Limpieza, y una sola selección. Resumen deja un resumen de una línea y un botón.
  Contar siempre lo mismo: grupos, no rutas.

**7. «Revisar» en todas las filas no ayuda a decidir**
- **Pantalla:** 04 y 11.
- **Qué pasa:** las 9 filas elegibles llevan el mismo punto ámbar, desde un modelo irrepetible hasta una carpeta
  `dist`. El orden por categoría pone 8,3 GB por delante de 53,2 GB.
- **Por qué duele:** una señal que siempre está encendida se ignora, también el día que importa.
- **Arreglo:** sustituir las dos columnas por dos grupos con nombre: «Se vuelve a crear solo» y «Míralo antes: no se
  recupera». Dentro, de mayor a menor.

**8. La Papelera se anuncia como protegida y se manda a vaciar a mano**
- **Pantalla:** 05, 11 y 14.
- **Qué pasa:** la fila muestra «Zona protegida». La revisión propone copiar `Clear-RecycleBin (solo tras confirmar)`,
  con una aclaración dentro del comando que impide ejecutarlo tal cual. La app sí sabe vaciarla, pero solo lo ofrece
  justo después de limpiar. La guía sale además aunque no se haya elegido.
- **Por qué duele:** vaciar la Papelera es lo que devuelve el espacio, y es lo más difícil de encontrar.
- **Arreglo:** fila propia «Papelera: 111,8 GB» en Limpieza y en Resumen, con «Vaciar la Papelera…» y su doble
  confirmación. Quitar el comando y enseñar guías solo en el detalle de cada fila.

**9. Al volver otro día, la acción principal no es la útil**
- **Pantalla:** 01 y 02; Explorar y Limpieza con análisis guardado.
- **Qué pasa:** el amarillo va a «Explorar» un mapa viejo. En el menú, Explorar pide un segundo «Explorar» y explica la
  memoria de la app. Limpieza sin análisis cargado solo dice «Escanea un disco…», sin botón (código:
  `CleanupView.tsx`, línea 271).
- **Por qué duele:** tres puertas y ninguna lleva directa a limpiar, cuando analizar tarda segundos.
- **Arreglo:** «Analizar ahora» en amarillo. Explorar abre el mapa guardado directamente, con una franja «Datos del 13
  dic · Analizar ahora». Limpieza muestra el mismo botón. Cargar un análisis guardado no pide permiso ni explica memoria.

**10. En Explorar no se puede elegir un bloque sin entrar en él**
- **Pantalla:** 06, 08, 09 y 10 (código: `Explorer.tsx`, líneas 429-458).
- **Qué pasa:** el clic entra y el panel sigue al ratón. Para pulsar un botón del panel hay que cruzar otros bloques, y
  cada uno sustituye el detalle. Solo el teclado permite dejar un bloque fijo.
- **Por qué duele:** se puede pulsar «Abrir en el Explorador» o «Añadir a la limpieza» sobre otra carpeta.
- **Arreglo:** un clic selecciona y fija el panel; doble clic, Intro o el botón «Entrar» bajan de nivel. El hover solo
  muestra una etiqueta junto al puntero. Los botones del panel actúan siempre sobre lo seleccionado.

**11. El mapa no nombra lo que ocupa más**
- **Pantalla:** 06, 08 y 10.
- **Qué pasa:** hay bloques grandes sin texto en el mosaico y ningún nombre en los anillos. Dentro de una carpeta casi
  todo es del mismo color, porque el color repite una categoría que ahí ya no distingue.
- **Por qué duele:** la vista que debe responder «qué ocupa» obliga a pasar el ratón bloque a bloque.
- **Arreglo:** nombre y tamaño en todo bloque donde quepan; en anillos, etiquetas en los arcos grandes. Dentro de una
  misma categoría, variar la claridad por hermano. El centro muestra lo señalado.

**12. El momento de confirmar habla como un informe de seguridad**
- **Pantalla:** 14 y diálogo de Windows.
- **Qué pasa:** se ven rutas de ejecutables partidas, SHA-256, «carpeta escribible por tu usuario» y «tabla de versiones
  conocidas». También en la herramienta ya verificada, donde no hay nada que decidir.
- **Por qué duele:** mete miedo sin dar un criterio, y enseña a saltarse los avisos.
- **Arreglo:** lo verificado no muestra nada técnico. Lo desconocido se explica en una frase y el resto va en
  «Detalles». Textos propuestos en el apartado 5.

### P2

**13. Lo protegido entierra lo accionable**
- **Pantalla:** 05 y 11.
- **Qué pasa:** más de una docena de filas sin acción, una por cada `.git`, mezcladas con una fila de 0 B que sí se puede
  marcar.
- **Por qué duele:** la lista parece el triple de larga y más difícil de lo que es.
- **Arreglo:** una línea plegada al final: «Protegido: 14 carpetas que Spacewise no toca · Ver». No listar lo que libera
  0 B. Tomar las cifras de los datos, no del ejemplo.

**14. Las cifras del mismo disco no cuadran entre sí**
- **Pantalla:** 01, 04 y 06.
- **Qué pasa:** C: tiene 162,8 GB libres en el riel y 159,6 GB en la barra. D: usa 638,4 GB en Resumen y 634,2 GB en
  Explorar. La biblioteca de juegos marca 450,2 GB como «Juegos», y la categoría Juegos suma 397,4 GB.
- **Por qué duele:** en una app de medir, un número que no cuadra quita credibilidad a todos.
- **Arreglo:** fechar los datos guardados junto a la cifra («159,6 GB libres el 13 dic»). En Explorar, una línea «Faltan
  4,2 GB del sistema». Una carpeta mezclada debe decir que contiene varias categorías.

**15. Resumen no contesta «¿cuánto puedo recuperar?»**
- **Pantalla:** 01, 02 y 04.
- **Qué pasa:** la respuesta hay que sumarla fila a fila. El total solo aparece tras marcar casillas.
- **Por qué duele:** es la pregunta que trae a la persona hasta aquí.
- **Arreglo:** bajo la barra: «Puedes recuperar hasta 16,6 GB que se vuelven a crear · 103,6 GB más si los revisas» y el botón
  «Elegir qué limpiar».

**16. «Análisis con permisos de administrador» compite sin explicar cuándo hace falta**
- **Pantalla:** 01, 02 y 04.
- **Qué pasa:** es un enlace en negrita y subrayado, en la esquina principal, que se parte en dos líneas. Su ayuda solo
  sale al pasar el ratón.
- **Por qué duele:** siembra la duda de si el análisis normal está incompleto.
- **Arreglo:** moverlo a un menú junto a «Analizar» y ofrecerlo donde aporta: en «Sistema y no contabilizado», con «Ver
  más con permisos de administrador».

**17. El historial no ayuda a volver atrás ni a seguir una pista**
- **Pantalla:** 15.
- **Qué pasa:** abre con C: aunque esté elegido D:. La gráfica apila una veintena de puntos de un día, y los cambios
  enseñan rutas de Windows sin enlace. Las limpiezas quedan más abajo.
- **Por qué duele:** la pregunta tras borrar es «¿qué quité y cómo lo recupero?», y no está a la vista.
- **Arreglo:** primero las limpiezas, con «Abrir la Papelera». Después, la evolución del disco elegido, con un punto por
  día y cada carpeta enlazada al mapa.

**18. Ajustes mezcla preferencias, mantenimiento y una función entera**
- **Pantalla:** 16 y 17.
- **Qué pasa:** diez apartados seguidos. «Limpieza programada» está al final, y vaciar una caché de análisis usa el rojo
  lleno que la identidad reserva al borrado definitivo.
- **Por qué duele:** la función que evita volver a tener el disco lleno no se encuentra, y el rojo pierde fuerza.
- **Arreglo:** llevar «Programar» a Limpieza. En Ajustes, tres grupos: General, Qué se limpia y Avanzado. Botón neutro
  para borrar análisis; rojo solo dentro del diálogo que lo confirma.

### P3

**19. El vocabulario cambia de una pantalla a otra**
- **Pantalla:** todas.
- **Qué pasa:** conviven «análisis» y «escaneo», «disco» y «unidad», «limpieza» como sección, acción y fila, y
  «Spacewise» y «spacewise».
- **Por qué duele:** obliga a comprobar si son cosas distintas.
- **Arreglo:** fijar «analizar», «disco», «limpieza» solo para la acción y «Spacewise» en el texto corrido.

**20. «Simular sin borrar» pide el mismo peso que limpiar**
- **Pantalla:** 13 y 14.
- **Qué pasa:** es el segundo botón del panel y lleva a un resultado que repite la revisión.
- **Por qué duele:** añade una opción en el momento que más claridad pide, y sugiere que la lista no es de fiar.
- **Arreglo:** moverlo a «Detalles». Quien lo busque lo encontrará; el resto no tiene que decidir sobre él.

## 5. Flujo de limpieza propuesto

**Principio:** dos pantallas, «Elegir» y «Confirmar», con un solo botón que borra. Lo habitual son cuatro clics: elegir un
grupo, continuar, limpiar y, si quiere el espacio ya, vaciar la Papelera.

Las cifras son las de las capturas y sirven de ejemplo.

### Paso 1. Elegir (pantalla Limpieza, la única lista)

Cabecera: **«Limpiar Data (D:)»** y, debajo, «Analizado hoy a las 15:16».

| Grupo | Qué contiene | Casilla de grupo | Texto bajo el título |
|---|---|---|---|
| **Se vuelve a crear solo** | Lo que se regenera | Sí | «Puede que algo tarde más la primera vez.» |
| **Míralo antes** | Lo que no se regenera | No, fila a fila | «Si vacías la Papelera, no vuelve.» |
| **Papelera** | Lo ya borrado que sigue ocupando | Acción propia | «Vaciar la Papelera…» |
| **Necesita administrador** | Solo si hay algo | Aparte | «Se borra sin pasar por la Papelera.» |
| **Protegido** | Plegado, sin casillas | No | «Spacewise no lo toca · Ver» |

- Se mantiene la regla actual de marcar de entrada solo lo seguro. Lo demás empieza sin marcar.
- Cada fila lleva nombre, una frase de qué se pierde y tamaño. Las rutas se abren al desplegarla.
- Dos rutas de la misma limpieza forman una sola fila: «Paquetes de pnpm sin usar · 2 carpetas».
- Los nombres dicen qué es, y lo técnico va detrás: «Carpetas que tus proyectos vuelven a crear (node_modules, dist…)».

**Pie fijo**

| Estado | Texto | Botón |
|---|---|---|
| Nada elegido | «Marca algo de la lista para continuar.» | **«Elige qué limpiar»**, con borde y sin amarillo. Recibe foco; al pulsarlo lleva a la primera casilla. |
| Algo elegido | «2 elegidas · 58,6 GB» | **«Continuar»**, amarillo |
| Preparando | «Comprobando qué se puede limpiar…» | «Continuar», ocupado |
| Error | «No se pudo preparar la limpieza. No se ha borrado nada.» | **«Reintentar»** |

### Paso 2. Confirmar (una sola pantalla y un solo botón)

Título: **«Esto es lo que se va a limpiar»**. Debajo: «Todavía no se ha borrado nada».

1. **Dos cifras, nunca sumadas.** «Va a la Papelera: 111,8 GB» y «Libre al terminar: hasta 8,4 GB».
2. **La lista exacta, en filas y no en tarjetas.** Nombre, carpetas, número de archivos, tamaño y «Quitar». Las carpetas
   se ven siempre, hasta tres por fila; el resto, con «Ver las 12 carpetas».
3. **Avisos solo si cambian la decisión**, en la propia fila: «No se regenera» o «El proyecto no funcionará hasta que
   reinstales sus dependencias».

| Situación | Texto junto al botón | Botón |
|---|---|---|
| Todo a la Papelera | «Podrás restaurarlo desde la Papelera.» | **«Mover 111,8 GB a la Papelera»** |
| Papelera y herramientas | «Lo de la Papelera se puede restaurar. Lo que limpia pnpm, no.» | **«Limpiar 4 elegidas»** |
| Solo herramientas | «No pasa por la Papelera y no se puede deshacer.» | **«Limpiar con pnpm»** |
| Algo para siempre | «8,3 GB se borrarán para siempre.» | **«Continuar al borrado definitivo…»** |
| Hay algo pendiente de permiso | «Una limpieza queda fuera hasta que le des permiso.» | El que toque, **activo** |
| Solo queda lo pendiente | «Da permiso a pnpm o vuelve y elige otra cosa.» | **«Dar permiso a pnpm…»** |
| Otra limpieza en curso | «Hay otra limpieza en marcha. Podrás seguir cuando termine.» | «Esperando…», se activa solo |
| Trabajando | «Moviendo a la Papelera: 2 de 4» | **«Detener»**: termina lo que está a medias y no empieza lo demás |

Botón secundario en todos los casos: **«Volver a elegir»**. Conserva la selección.

**Por qué es una sola confirmación.** Continuar no confirma: prepara la lista exacta. Solo el botón del paso 2 borra. El
diálogo de Windows aparece únicamente en estos casos:

- **Borrado definitivo:** se mantienen las dos confirmaciones actuales, la de la app y la de Windows con su casilla.
- **Vaciar la Papelera:** también las dos, porque borra todo su contenido y no solo lo de Spacewise.
- **Unidad extraíble:** la confirmación que nombra la unidad.
- **Herramienta desconocida:** la de dar permiso, que no borra nada.

### Qué se esconde tras «Detalles»

| Siempre a la vista | Tras «Detalles», en cada fila |
|---|---|
| Nombre, qué se pierde y si se regenera | Comando exacto, con «Copiar» |
| Carpetas afectadas, archivos y tamaño | Ruta del ejecutable y SHA-256 |
| Destino: Papelera, herramienta o para siempre | Resultado y motivo técnico de la comprobación |
| Que falta un permiso, o que algo no se puede limpiar | Guía manual y archivo de configuración que la bloquea |
| | Cambiar el destino a «Para siempre», donde se permita |
| | «Simular sin borrar» |

«Detalles» es un botón real, con estado abierto o cerrado para lectores de pantalla. Nunca guarda dentro un aviso que
cambie la decisión.

### Aprobar una herramienta desconocida sin frenar el resto

La fila sale de la lista principal y pasa a un bloque propio debajo: **«Falta tu permiso (1)»**.

> **Paquetes de pnpm sin usar · hasta 5,4 GB**
> Esta limpieza la hace pnpm 10.33.0. Spacewise no conoce esa versión y no puede asegurar que sea la original.
> Dale permiso solo si la instalaste tú.
>
> **[Dar permiso a pnpm…]**  [Dejarla fuera]  Detalles

1. **De entrada queda fuera**, y no suma en las cifras ni en el botón.
2. «Dar permiso a pnpm…» abre el diálogo de Windows, con «Cancelar» por defecto. Título: «¿Permitir que Spacewise use
   esta copia de pnpm?». Botones: **«Permitir esta copia»** y **«Cancelar»**. La ruta, el motivo y el SHA-256 siguen ahí.
3. Si acepta, la fila sube a la lista y las cifras cambian: «Permiso dado. Se añadió a la limpieza».
4. Si cancela: «Sin permiso. Esta limpieza queda fuera».
5. El permiso vale solo para ese archivo exacto, como ahora. Debe poder verse y retirarse en Ajustes, «Herramientas
   permitidas».
6. Si la herramienta es **no confiable** o está **bloqueada**, no hay botón de permiso: «No se puede limpiar: el archivo
   cambió desde que se instaló». El motivo debe decir qué hacer cuando haya algo que hacer.

**Qué exige por dentro.** El motor pide que la orden coincida con el plan, así que lo pendiente se quita rehaciendo el
plan, no ignorándolo. Por eso el hallazgo 1 va primero.

### Paso 3. Resultado

| Situación | Título | Acción principal |
|---|---|---|
| Hay cosas en la Papelera | **«Listo: 111,8 GB están en la Papelera»** y «Siguen ocupando sitio hasta que la vacíes.» | **«Vaciar la Papelera…»** |
| Solo herramientas | **«Listo: ahora tienes 6,1 GB más»**, medido y no estimado | **«Volver al resumen»** |
| Parcial | **«Se limpiaron 3 de 4»** y primero lo que falló, con el motivo en una frase | «Reintentar lo que falló» |
| Detenido | **«Paraste la limpieza»** con lo hecho y lo no empezado | «Volver a elegir» |

Con cosas en la Papelera, la acción secundaria es **«Dejarlo ahí por ahora»**. Ese espacio pendiente sigue visible
después, en Resumen y en Limpieza.

### Antes y después, con el mismo caso

| | Ahora | Propuesta |
|---|---|---|
| Listas donde elegir | 2 | 1 |
| Pantallas hasta limpiar, tras analizar | 2 | 2 |
| Decisiones obligatorias sobre herramientas | 1, bloqueante | 0 |
| Códigos técnicos a la vista | 2 comandos y 2 SHA-256 | 0 |
| Botones apagados sin explicar | 2 | 0 |
| Diálogos para mover a la Papelera | 1, por la herramienta | 0 |

### Accesibilidad del flujo

- Al cambiar de paso, el foco va al título. Al volver, a la fila de la que se salió.
- Las cifras se anuncian con cortesía al marcar o quitar, sin repetir toda la lista.
- Los grupos son encabezados reales y las casillas de grupo tienen estado intermedio.
- Un botón que explica qué falta debe recibir foco. Hoy el apagado se salta con el tabulador.
- «No se regenera» y «Falta tu permiso» son texto, no solo color.

## 6. Orden recomendado

1. **Corregir el fallo de destinos y aprobaciones** (hallazgo 1), con su prueba.
2. **Desbloquear y decir la verdad:** hallazgos 2, 3, 4, 5 y 8. Cambian el resultado sin rehacer la app.
3. **Una sola lista y el flujo de dos pasos:** hallazgos 6, 7, 12, 13 y 15.
4. **Explorar y vuelta otro día:** hallazgos 9, 10, 11 y 14.
5. **Ordenar el resto:** hallazgos 16 a 20.

**Cómo saber si funcionó.** Pedir a cinco personas que ganen 5 GB en un disco de prueba, sin ayuda. Deben acertar cuánto
espacio ganarán antes de pulsar, terminar en menos de un minuto y saber decir dónde quedó lo borrado.

## 7. Preguntas para decidir

1. ¿Debe la app recomendar algo («empieza por aquí») o solo informar?
2. ¿«Simular sin borrar» aporta algo cuando la lista ya es exacta?
3. ¿Cuánto tiempo sirve un análisis guardado antes de que convenga analizar solo al abrir?

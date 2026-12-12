# Guía de usuario de Spacewise

> English version: [guide.en.md](guide.en.md). Las dos versiones dicen lo mismo; si no coinciden, manda esta.

Esta guía es para quien no es técnico. Explica, pantalla por pantalla, qué hace Spacewise y cómo usarlo sin
miedo. Los nombres de botones y pantallas son los que ves en la app en español.

## Índice

1. [Qué es Spacewise y qué no hace](#1-qué-es-spacewise-y-qué-no-hace)
2. [Instalar](#2-instalar)
3. [Primer escaneo y pantalla Resumen](#3-primer-escaneo-y-pantalla-resumen)
4. [Explorar](#4-explorar)
5. [Limpieza](#5-limpieza)
6. [Limpieza programada](#6-limpieza-programada)
7. [Ajustes](#7-ajustes)
8. [Actualizaciones](#8-actualizaciones)
9. [La línea de comandos (spacewise-cli)](#9-la-línea-de-comandos-spacewise-cli)
10. [Privacidad, problemas y reportes](#10-privacidad-problemas-y-reportes)

## 1. Qué es Spacewise y qué no hace

Spacewise te enseña en qué se está usando el espacio de tus discos y te ayuda a liberar el que sobra: archivos
temporales, cachés de programas, descargas de actualizaciones y cosas parecidas.

Lo que **sí** hace:

- Mide tus discos y te muestra el resultado en gráficos y listas.
- Te propone qué se puede limpiar, con una explicación de **qué se pierde** en cada caso.
- Te enseña una **vista previa** antes de tocar nada. Hasta que confirmes, no se mueve ni se borra nada.

Lo que **no** hace:

- **No borra nada fuera de sus reglas.** Solo limpia lugares conocidos, que vienen en una lista cerrada dentro del
  programa. Tus documentos, fotos y demás archivos personales no están en esa lista. Las zonas del sistema aparecen
  como «Zona protegida»: solo se miden, sin acciones.
- **Por defecto, todo va a la Papelera.** Puedes recuperarlo desde ahí. El borrado definitivo existe solo para unas
  pocas reglas seguras y pide una confirmación extra (ver [Limpieza](#5-limpieza)).
- **No usa la red,** salvo para comprobar si hay una versión nueva (y eso se puede apagar en Ajustes).
- La app funciona siempre sin permisos de administrador. Solo si tú pides algo que los necesita, Windows te pregunta
  antes (ver [Limpiar con permisos de administrador](#limpiar-con-permisos-de-administrador)).
- **No limpia unidades extraíbles** (memorias USB, por ejemplo): se escanean y se muestran, para que veas qué
  ocupan, pero sin botón de limpiar. Las unidades de red, de CD y de RAM no entran en el escaneo.

## 2. Instalar

### Antes de empezar

- Spacewise es para **Windows 10 (versión 22H2 o posterior) y Windows 11, de 64 bits**.
- Necesita **WebView2** (el motor de páginas de Microsoft). Si no está instalado, la app lo dice y no abre ninguna
  ventana.

### Instalador

El instalador instala Spacewise **solo para tu usuario**, en `C:\Users\usuario\AppData\Local\Programs\Spacewise`.
No pide permisos de administrador y no te deja elegir otra carpeta.

Mientras la firma de pago no esté contratada, Windows puede mostrar un aviso de **SmartScreen** («Windows protegió
su PC») al abrir el instalador. Es normal con un programa sin firma de pago. Para seguir, pulsa «Más información» y
después «Ejecutar de todas formas». Si prefieres comprobar la descarga antes, la
[guía de firma](signing.es.md) explica cómo mirar su hash (SHA-256).

### Versión portable

La versión portable es un zip que no se instala. Descomprímelo en una carpeta propia y vacía, y abre `Spacewise.exe`.

**Puedes ponerla en cualquier carpeta**: el Escritorio, Descargas, `D:\Herramientas`, una USB. La portable no se niega a arrancar por los permisos de su carpeta ni por el disco donde está. Su carpeta `data\` se protege con permisos propios en cuanto se puede (en un disco FAT32 o exFAT no se puede, y se queda sin protección). Lo que sí exige NTFS es el disco que **escaneas**: las unidades FAT32 o exFAT se ven en la lista, con «Formato no compatible», pero no se pueden escanear.

Lo que cambia en la versión portable:

- **Tareas programadas solo en una carpeta propia de una unidad fija.** Con el fichero `portable`, en una unidad fija
  (no en una memoria USB ni en red) y en una carpeta en la que solo tu usuario puede escribir, la sección
  [Limpieza programada](#6-limpieza-programada) funciona con el `spacewise-cli.exe` de esa carpeta. Si mueves la
  carpeta, esas tareas no hacen nada y Spacewise te avisa la próxima vez que lo abras.
- **Se actualiza sola solo si lo confirmas.** Si hay una versión nueva, te avisa. Si la versión trae el zip portable
  firmado, «Descargar» lo baja, comprueba su firma y cambia los programas la próxima vez que abras Spacewise; si el
  cambio falla, se quedan los de antes. Si no, te ofrece «Abrir la página de descargas».
- **No añade su carpeta a la búsqueda de DLL:** el programa nunca carga bibliotecas desde ahí. Eso no quita la
  necesidad de ponerla en una carpeta de tu perfil.

**Dónde guarda sus datos.** Depende de un **fichero** llamado `portable` (sin extensión) que tiene que estar en la
misma carpeta que `Spacewise.exe`:

- **Con el fichero `portable`:** los datos van a la carpeta `data` junto al `.exe`. Si `portable` es una carpeta, o
  `data` no es de fiar (por ejemplo, otro usuario puede escribir en ella), la app no arranca y lo dice; nunca cambia
  en silencio a la otra ubicación.
- **Sin él:** los datos van a `C:\Users\usuario\AppData\Local\Spacewise`, igual que en la versión instalada.

**Cómo actualizar la versión portable a mano.** Descarga el zip nuevo desde la página de descargas, descomprímelo en
una carpeta nueva y vacía, copia allí tu fichero `portable` y, si quieres conservar tus datos, la carpeta `data`.
Cuando compruebes que la nueva funciona, borra la carpeta antigua.

## 3. Primer escaneo y pantalla Resumen

Al abrir Spacewise ves a la izquierda la lista de **Discos** (con cuánto espacio libre queda en cada uno) y las
secciones **Resumen**, **Explorar**, **Limpieza** y **Ajustes**.

1. Elige un disco. Si no hay ninguno elegido, la app dice «Elige un disco para empezar».
2. Pulsa **Escanear este disco**. Verás cuánto se ha leído hasta ahora y «Lo más grande por ahora». Puedes pulsar
   **Cancelar** en cualquier momento; si cancelas no se guarda nada y se conserva el escaneo guardado anterior del
   disco.
3. Al terminar, el Resumen muestra:
   - **En qué se usa el disco:** una barra por categorías (Juegos, Aplicaciones, Sistema, Desarrollo, Otros,
     Temporales y cachés, Archivos personales, Nube, Libre y «Sistema y no contabilizado»). Con **Ver como tabla**
     la tienes en forma de tabla con tamaño y parte del disco.
   - **Qué se puede liberar:** la lista de recomendaciones, de mayor a menor, cada una con su nivel de riesgo
     (Seguro, Revisar o Peligroso), si se vuelve a generar sola y qué se pierde.

El escaneo solo lee nombres y tamaños: no abre tus archivos. Los archivos de la nube (por ejemplo OneDrive) que no
están descargados cuentan como 0 bytes en tu disco y no se descargan.

### Escaneos guardados

Al terminar un escaneo, Spacewise lo guarda en tu equipo, uno por disco. La próxima vez que abras la app, o tras
escanear otro disco, el Resumen de ese disco dice **Último escaneo del** con su fecha, su barra por categorías y un
botón **Explorar**. En memoria se guarda un solo escaneo a la vez: **Explorar** carga ese escaneo guardado en lugar del
que hay en memoria, que también sigue guardado.

Un escaneo guardado es para mirar, no para limpiar: sus recomendaciones salen como «estimadas a partir del análisis
del» día en que se hizo, y **Limpieza** dice «Estos datos son del … y pueden haber cambiado. Vuelve a analizar para
limpiar» con un botón **Analizar ahora**.

### Análisis con permisos de administrador

El enlace **Análisis con permisos de administrador** lee el índice de archivos de la unidad en lugar de recorrer carpeta
por carpeta. Windows te pide permiso antes. El resultado es el mismo, y además incluye las carpetas que tu usuario no
puede leer. También suele ser más rápido. Si el índice de una unidad no se puede leer, Spacewise hace el análisis
normal, que sigue siendo el de siempre y no pide nada.

El siguiente análisis con permisos de administrador de esa unidad lee solo lo que cambió desde el anterior, mientras
Windows conserve el registro de esos cambios; si no, vuelve a leer el índice entero.

## 4. Explorar

**Explorar** te deja ver carpeta por carpeta qué ocupa más. Necesitas haber escaneado el disco antes (si no, dice
«Escanea un disco en Resumen para explorarlo»). Al cerrar la app, o tras escanear otro disco, Explorar ofrece el
escaneo guardado del disco, con su fecha: pulsa **Explorar** para cargarlo. Puedes bajar a cualquier profundidad, y
**Mostrar en el Explorador** sigue funcionando con las carpetas que todavía existen.

- Puedes cambiar el **Tipo de gráfico** entre **Anillos** y **Mosaico**.
- Pulsa un bloque para entrar en esa carpeta; arriba, la **Ruta** te permite volver atrás.
- Las cosas pequeñas se agrupan en «Otros (N elementos)» y no se pueden abrir.
- Las zonas del sistema salen como «Zona protegida: solo se mide, sin acciones».

Aquí solo se mira: desde Explorar no se borra nada. Sobre un escaneo guardado, Explorar no ofrece añadir nada a la
limpieza.

## 5. Limpieza

La pantalla **Limpieza** repite la lista de recomendaciones del Resumen y es desde donde se limpia.

### Elegir qué limpiar

Arriba ves «Se podrían liberar hasta …». Marca lo que quieras limpiar (**Elegir …**) y abajo ves cuántos has elegido
y su tamaño. Cada recomendación te dice:

- su riesgo: **Seguro**, **Revisar** o **Peligroso**;
- **Qué se pierde**: una frase en llano de lo que dejarás de tener (por ejemplo, la copia local de paquetes de npm,
  que npm vuelve a bajar cuando la necesita);
- cómo se limpia: **A la Papelera**, **Borrar** o **Comando de la herramienta**;
- **Se vuelve a generar**, cuando el programa lo recrea solo.

Las recomendaciones seguras vienen marcadas; las de riesgo las tienes que marcar tú a propósito.

### Reglas solo informativas

Algunas reglas no se limpian desde Spacewise y solo te informan: una unidad extraíble o algo peligroso de tocar que no
tiene una herramienta oficial que lo limpie. Otras son **solo guía**: Spacewise no ejecuta nada, te da el comando
oficial y un botón **Copiar** para que lo pegues tú en tu terminal, si quieres. Y algunas traen el botón **Abrir Configuración**, que abre la página
de Configuración de Windows que corresponde (la app solo abre páginas de una lista cerrada).

### Limpiar con permisos de administrador

Lo que pertenece a Windows (sus temporales, las descargas de Windows Update ya instaladas, los informes de errores, la
instalación anterior…) aparece en un grupo aparte, **Necesitan permisos de administrador**, siempre sin marcar.

1. Marca lo que quieras y pulsa **Limpiar con permisos de administrador**.
2. Spacewise te enseña la lista y te pide que confirmes. **Nada de esto pasa por la Papelera**: no se puede deshacer. Lo
   más delicado (la hibernación y el almacén de componentes de Windows) pide además marcar una casilla, y se hace con la herramienta oficial de Windows.
3. Windows muestra su propio aviso para `spacewise-helper.exe`, un programa pequeño que va junto a la app. Mientras no
   haya firma de pago, dirá «Editor desconocido». Si dices que no, no se hace nada.

Al terminar ves el resultado de cada regla. El ayudante se cierra solo al acabar, o tras un minuto sin trabajo: no queda
ningún servicio ni tarea con permisos de administrador.

Si en el aviso de Windows tienes que escribir la contraseña de **otra** cuenta, la acción no se hará: el ayudante solo
atiende a la cuenta que abrió Spacewise.

### Revisar limpieza

Con **Revisar limpieza** pasas a una pantalla con una tarjeta por cada cosa elegida: qué se pierde, cómo se limpia
(a la Papelera, para siempre o con la propia herramienta, y en ese caso el **comando exacto**) y las rutas afectadas.
A la derecha, el panel **Se liberarán** muestra el total, cuánto va a cada destino y cuánto espacio libre quedará.
Puedes pulsar **Simular sin borrar** para ver qué pasaría sin cambiar nada, o **Volver a la lista** para cambiar la
selección. Cuando estés conforme, pulsa **Limpiar**. Hasta ese momento no se ha borrado nada.

### Papelera frente a borrado definitivo

- Lo normal es **A la Papelera**. Verás «Movido a la Papelera: …». Ojo: el espacio no se libera de verdad hasta
  que vacíes la Papelera; para eso hay **Vaciar la Papelera…** (borra **todo** lo que haya en la Papelera, no solo
  lo que movió Spacewise).
- Si Windows no puede enviar un elemento a la Papelera (por ejemplo, porque es más grande que la cuota de la
  Papelera de su unidad), no se borra en silencio: queda en su sitio.
- Solo para unas pocas reglas seguras aparece la casilla **Borrar definitivamente, sin Papelera**. Si la marcas,
  la app te lo advierte («se borra para siempre… no se puede deshacer») y después **Windows te pide la confirmación
  final** en un cuadro que la app no puede pulsar por ti.

### Herramientas externas y «versión desconocida»

Algunas limpiezas usan un programa oficial (por ejemplo npm, pip o uv). Spacewise lo ejecuta con argumentos fijos,
sin pasar por una shell, y antes lo **verifica** (firma y versión). La vista previa te dice el estado:

- **Herramienta verificada:** se ejecuta con normalidad.
- **Versión desconocida: pide tu confirmación:** el programa parece el verdadero pero no es una versión que la app
  conozca. No se ejecuta hasta que pulses **Aprobar esta herramienta** (y confirmes en el cuadro de Windows).
- **No confiable / Sin verificar:** no se ejecuta, nunca. Pasa si la firma no es válida, si el publicador no es el
  esperado o si los ficheros no cuadran con la versión conocida.

Tres casos que conviene entender:

- **`cargo-cache` instalado con `cargo install`** siempre sale como «versión desconocida». Es normal: se compila en
  tu equipo, no tiene firma ni un hash publicado que Spacewise pueda conocer de antemano. Tú decides si lo apruebas;
  en las tareas programadas, que corren sin nadie delante, se salta.
- **Shims de corepack.** Si `pnpm` o `yarn` son envoltorios (shims) que instala corepack, Spacewise no lanza
  corepack: busca el paquete real en la caché de corepack y verifica ese.
- **«Revocación no comprobable».** La firma parece válida, pero Spacewise no pudo comprobar si el certificado fue
  revocado (solo mira la caché local de Windows, sin conectarse). El resultado es «versión desconocida», nunca
  «verificada».

### Registro de operaciones

**Ver registro** muestra todo lo que se ha hecho, con la «ruta original, para restaurar desde la Papelera».
**Exportar registro…** lo guarda en un archivo.

#### Restaurar lo que se envió a la Papelera

Lo que Spacewise movió a la Papelera se restaura como cualquier archivo borrado: abre la **Papelera de reciclaje de
Windows**, busca el elemento y elige «Restaurar». Si no recuerdas de dónde venía, mira su «ruta original» en el
registro de operaciones. El registro está en tu carpeta de datos (`<datos>\operations\`, ver
[la línea de comandos](#9-la-línea-de-comandos-spacewise-cli)) y se rota al llegar a 10 MB, con un máximo de 5
ficheros. Si ya vaciaste la Papelera, el elemento no se puede restaurar.

## 6. Limpieza programada

Está en **Ajustes**, en la sección **Limpieza programada**. **Spacewise no queda abierto**:
es Windows quien lanza la limpieza a la hora elegida, solo con tu usuario y sin administrador. Solo está en la
versión instalada.

Para crear una, pulsa **Nueva tarea** y elige:

- el **Disco**;
- la **Frecuencia** (**Cada día** o **Días elegidos**) y la **Hora**;
- el **Modo**: **Solo escanear y avisar** (no mueve nada) o **Limpiar** (envía a la Papelera las reglas elegidas);
- las **Reglas**, entre las seguras. Hay que haber escaneado el disco antes para poder elegirlas. Las que usan una
  herramienta externa solo corren si queda verificada en esa ejecución.

Cada tarea muestra «Próxima ejecución». Puedes **Editar** o **Borrar** una tarea.

**El freno de seguridad.** Si una regla va a mover mucho más de lo habitual, se salta. Se ajusta con tres números:
las **veces la mediana** (cuántas veces más que lo normal), el **mínimo en GB** y las **ejecuciones de referencia**
(sobre cuántas ejecuciones anteriores se calcula lo normal). Una regla se salta solo si pasa **las dos** cosas: supera
ese número de veces su mediana y además el mínimo. Puedes apagarlo («Freno desactivado»).

**Último resultado y avisos.** Cada tarea enseña su «Última ejecución»: «Escaneo hecho» o «Limpieza hecha»
(con cuánto se podría liberar o se movió a la Papelera), «No se ejecutó», «La tarea no era válida» o «Falló», con el
motivo, las reglas frenadas y los avisos. Un resultado que no has visto sale marcado como **Sin ver**, y al abrir la
app aparece el aviso «Última ejecución programada:», que puedes quitar con **Cerrar aviso**.

## 7. Ajustes

- **Idioma:** Español o English.
- **Accesibilidad:** «Usar patrones además del color» añade rayas y puntos a las barras, al mapa de Explorar y a los
  distintivos de riesgo, para distinguirlos sin depender del color (útil con daltonismo).
- **Tamaño que se muestra:** «En disco» (lo que ocupa de verdad) o «Lógico» (la suma de los bytes de cada archivo).
- **Tema:** Sistema (por defecto, sigue el modo claro u oscuro de Windows), Claro u Oscuro. Se aplica al momento.
- **Carpetas de proyectos y de Steam:** se detectan solas y ya no se editan aquí. Si una herramienta instalada
  (Steam, o las de desarrollo) no se encuentra, **Limpieza** lo avisa en su pantalla con el botón **Elegir carpeta**;
  si la herramienta no está instalada, sus reglas simplemente no aparecen.
- **Actualizaciones:** ver [Actualizaciones](#8-actualizaciones).
- **Escaneos guardados:** cuántos escaneos guardados hay y cuánto ocupan, con **Borrar escaneos guardados**. Borrarlos
  no toca nada de tus discos; el siguiente escaneo de cada disco lo vuelve a guardar.
- **Datos locales → Borrar datos locales…:** borra las preferencias, los escaneos guardados y el registro de
  operaciones, y los ajustes vuelven a los de fábrica. En la versión instalada también quita las tareas programadas
  de Spacewise en Windows; en la portable no se toca ninguna tarea (no crea ninguna). **No borra** lo que ya enviaste
  a la Papelera ni desinstala el programa. Al terminar, te dice cuántos archivos y carpetas quitó.

## 8. Actualizaciones

En Ajustes, «Buscar actualizaciones al abrir la app» está activado o apagado a tu gusto, y **Buscar ahora** lo
comprueba a la vez. Apagado, la app no hace ninguna petición de red. **Nunca se instala nada sin tu confirmación**:
si hay una versión nueva ves sus «Novedades» y eliges **Instalar** o **Ahora no**. Cada actualización va firmada y
la app rechaza las que no cuadren.

En la versión portable no hay instalación automática: sale un aviso con **Abrir la página de descargas**.

## 9. La línea de comandos (spacewise-cli)

`spacewise-cli.exe` es la versión de consola del motor. Es para quien quiere usarlo desde un script o una ventana
de PowerShell; si no, puedes ignorarlo.

**Cómo lanzarlo.** Es un programa de subsistema `windows`, así que desde `cmd.exe` o PowerShell **no espera ni imprime
de forma fiable**. Desde una consola, lánzalo así:

```bat
start /wait spacewise-cli.exe <subcomando>
```

Escribe `spacewise-cli --help` (o `spacewise-cli <comando> --help`) para ver la ayuda.

| Comando | Qué hace |
| --- | --- |
| `spacewise-cli scan C:` | Escanea un disco o carpeta, solo lectura. Escribe un informe en JSON. `--top 10` cambia cuántos elementos grandes lista (20 por defecto). |
| `spacewise-cli plan C:` | Escanea y guarda un plan de limpieza con los candidatos seguros. Da un identificador del plan. |
| `spacewise-cli clean <id-del-plan>` | Ejecuta ese plan guardado (a la Papelera). Con `--dry-run` solo cuenta lo que haría, sin tocar nada. |
| `spacewise-cli clean --task <id>` | Ejecuta una tarea programada. Es lo que lanza Windows; normalmente no lo usas tú. |
| `spacewise-cli bench <disco>` | Mide un escaneo completo, solo lectura. **Imprime su resultado en JSON** al adjuntarse a la consola. |
| `spacewise-cli wait-idle` | Espera a que no haya otro `spacewise-cli` en marcha (`--timeout <segundos>`, 60 por defecto; `--kill-on-timeout` termina esos procesos al vencer el plazo). Lo usa el instalador. |
| `spacewise-cli tasks remove-all` | Borra las tareas programadas de Spacewise. Lo usa el desinstalador. Solo en la versión instalada: la portable lo rechaza. |

Ejemplo de una limpieza a mano, primero simulada:

```powershell
spacewise-cli plan C:
spacewise-cli clean <id-del-plan> --dry-run
spacewise-cli clean <id-del-plan>
```

Códigos de salida: 0 todo bien, 1 error, 2 uso incorrecto (no se tocó nada), 5 hay otra limpieza en curso.

`wait-idle` usa otros códigos: **0** quedó libre (no hubo que terminar nada), **3** venció el plazo y se terminaron
los procesos que lo retenían, **4** venció el plazo y no se pudo liberar (el instalador aborta la actualización con
un mensaje).

El registro de problemas del CLI está en `<datos>\logs\spacewise-cli.log`, donde `<datos>` es
`C:\Users\usuario\AppData\Local\Spacewise` (instalada, o portable sin fichero `portable`) o la carpeta `data` junto
al programa (portable con fichero `portable`). Las
operaciones de limpieza quedan en `<datos>\operations\`.

## 10. Privacidad, problemas y reportes

**Privacidad.** Sin telemetría; lo único que sale de tu equipo es la comprobación de actualizaciones, y se puede
apagar. Todo lo demás se queda en tu PC. Detalle en [Privacidad](privacy.es.md).

**Solución de problemas**

- **El antivirus se queja o bloquea algo.** Spacewise mueve archivos y usa un instalador sin firma de pago, y
  algunos antivirus lo miran con recelo. Comprueba el hash de tu descarga con la [guía de firma](signing.es.md)
  y, si coincide, añade la carpeta del programa a las excepciones de tu antivirus.
- **Avisos de la nube.** Los archivos de OneDrive u otras nubes que no están descargados cuentan como 0 bytes
  locales, y Spacewise no los toca ni los descarga. Liberar espacio de esos archivos se hace desde el propio
  programa de la nube.
- **La versión portable no arranca.** Casi siempre es porque está en una carpeta donde otros pueden escribir, o
  en un disco que no es NTFS. Muévela a una carpeta de tu perfil, como `C:\Users\usuario\Apps\Spacewise`.
- **«Hay otra limpieza en curso».** Solo puede haber una limpieza a la vez; espera a que termine.

**Reportar un fallo.** Abre un asunto en [GitHub Issues de `ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues).
Cuenta qué hacías, qué esperabas y qué pasó, sin rutas ni datos personales. Si el fallo es de **seguridad**, no lo
publiques: usa los Security Advisories de GitHub como explica [SECURITY.es.md](../SECURITY.es.md).

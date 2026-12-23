# Guía de usuario de Spacewise

> English version: [guide.en.md](guide.en.md). Las dos versiones dicen lo mismo; si no coinciden, manda esta.

Esta guía es para quien no es técnico. Explica, pantalla por pantalla, qué hace Spacewise y cómo usarlo sin
miedo. Los nombres de botones y pantallas son los que ves en la app en español.

## Índice

1. [Qué es Spacewise y qué no hace](#1-qué-es-spacewise-y-qué-no-hace)
2. [Instalar](#2-instalar)
3. [Primer análisis y pantalla Resumen](#3-primer-análisis-y-pantalla-resumen)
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
  programa. Tus documentos y fotos no están en esa lista (de Descargas solo puede proponer instaladores, para que los
  revises). Las zonas del sistema salen como protegidas, con un candado: solo se miden. Solo si lo pides tú (duplicados
  o modo experto) va algo más a la Papelera.
- **Lo que Spacewise limpia él mismo va a la Papelera,** y puedes recuperarlo desde ahí. Lo que limpian las
  herramientas externas (npm, pnpm…) y las limpiezas de administrador no pasa por ella y **no se puede recuperar**; la
  app lo dice antes de que confirmes. El borrado definitivo de lo demás es opcional, solo para unas pocas reglas
  seguras, y pide una confirmación extra (ver [Limpieza](#5-limpieza)).
- **No usa la red,** salvo para comprobar si hay una versión nueva (y eso se puede apagar en Ajustes) y, solo si lo
  permites, para enviar informes de error.
- La app funciona siempre sin permisos de administrador. Solo si tú pides algo que los necesita, Windows te pregunta
  antes (ver [Limpiar como administrador](#limpiar-como-administrador)).
- **No limpia las unidades de red,** aunque sí las analiza. **En las unidades extraíbles** (memorias USB, por ejemplo)
  solo limpia si son NTFS y tienen la Papelera activa: solo archivos, siempre a la Papelera y tras una confirmación
  aparte que nombra la unidad; nada viene marcado, y ahí no actúan las limpiezas de herramientas ni las de
  administrador. Las demás extraíbles se analizan, pero no se limpian. Las de CD y de RAM no entran en el análisis.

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

**Puedes ponerla en cualquier carpeta**: el Escritorio, Descargas, `D:\Herramientas`, una USB. La portable no se niega a arrancar por los permisos de su carpeta ni por el disco donde está. Su carpeta `data\` se protege con permisos propios en cuanto se puede (en un disco FAT32 o exFAT no se puede, y se queda sin protección). Lo que sí exige NTFS es el disco fijo que **analizas**: un disco fijo en FAT32 o exFAT sale en la lista con «Formato no compatible». Las memorias USB y los discos extraíbles se analizan en cualquier formato, pero el análisis como administrador solo existe en NTFS.

Lo que cambia en la versión portable:

- **Tareas programadas solo en una carpeta propia de una unidad fija.** Con el fichero `portable`, en una unidad fija
  (no en una memoria USB ni en red) y en una carpeta en la que solo tu usuario puede escribir, la sección
  [Limpieza programada](#6-limpieza-programada) funciona con el `spacewise-cli.exe` de esa carpeta. Si mueves la
  carpeta, esas tareas no hacen nada y Spacewise te avisa la próxima vez que lo abras.
- **Se actualiza sola solo si lo confirmas.** Si hay una versión nueva, te avisa. Si la versión trae el zip portable
  firmado, «Descargar» lo baja, comprueba su firma y cambia los programas la próxima vez que abras Spacewise; si el
  cambio falla, se quedan los de antes. Si no, te ofrece «Abrir la página de descargas».
- **No añade su carpeta a la búsqueda de DLL:** el programa nunca carga bibliotecas desde ahí.

**Dónde guarda sus datos.** Depende de un **fichero** llamado `portable` (sin extensión) que tiene que estar en la
misma carpeta que `Spacewise.exe`:

- **Con el fichero `portable`:** los datos van a la carpeta `data` junto al `.exe`. Si ahí no se puede escribir, o `data`
  es un enlace o un fichero, la app no arranca y lo dice; nunca cambia en silencio a la otra ubicación.
- **Sin él:** los datos van a `C:\Users\usuario\AppData\Local\Spacewise`, igual que en la versión instalada.

**Cómo actualizar la versión portable a mano.** Descarga el zip nuevo desde la página de descargas, descomprímelo en
una carpeta nueva y vacía, copia allí tu fichero `portable` y, si quieres conservar tus datos, la carpeta `data`.
Cuando compruebes que la nueva funciona, borra la carpeta antigua.

## 3. Primer análisis y pantalla Resumen

Al abrir Spacewise ves a la izquierda la lista de **Discos** (con cuánto espacio libre queda en cada uno), la **Nube** si
tienes Google Drive para computadoras, y las secciones **Resumen**, **Explorar**, **Limpieza**,
**Duplicados**, **Historial**, **Ajustes** y **Acerca de**. Con el teclado, Alt y un número del 1 al 7 abre cada una.

La primera vez, la bienvenida te deja analizar ya, **Ver el recorrido** o **Leer la guía**. El recorrido te enseña cada
funcionalidad clic a clic, con un disco de ejemplo: no lee ni toca el tuyo. Esta guía está también dentro de la app, sin
internet: pulsa **?** arriba a la derecha, o F1, y se abre por el tema de la pantalla en la que estás. Desde ahí puedes
buscar, repetir el recorrido o ver solo el de un tema.

La ventana recuerda su tamaño y su sitio. Si esa pantalla ya no está conectada, se abre centrada en la principal.

1. Elige un disco.
2. Pulsa **Analizar ahora**. Verás cuánto se ha leído y «Lo más grande hasta ahora». Puedes pulsar **Cancelar análisis**
   en cualquier momento; si cancelas no se guarda nada y se conserva el análisis anterior del disco.
3. Al terminar, el Resumen muestra:
   - **En qué se usa el disco:** una barra por categorías (Juegos, Aplicaciones, Sistema, Desarrollo, Otros,
     Temporales y cachés, Archivos personales, Nube, «Sistema y no contabilizado» y Libre). Con **Ver como tabla** la
     tienes en forma de tabla, con tamaño y parte del disco.
   - **Cuánto se podría liberar:** una frase con lo que se vuelve a crear solo y otra con lo que conviene mirar antes.
     **Elegir qué limpiar** te lleva a [Limpieza](#5-limpieza).
   - **En la Papelera:** lo que ocupa la Papelera de ese disco, con **Vaciar la Papelera…**.
   - **Qué ha cambiado:** las carpetas que más crecieron (en rojo, con un más) o menguaron (en verde, con un menos) desde
     el análisis anterior. Pulsa una para verla en el mapa. Aparece a partir del segundo análisis del disco.

El análisis solo lee nombres y tamaños: no abre tus archivos. Los archivos de la nube (por ejemplo, de OneDrive) que no
están descargados cuentan como 0 bytes en tu disco y no se descargan.

Si un tamaño lleva delante **hasta**, es un máximo: una parte la decide la herramienta que limpia (npm, pnpm, Windows…) y
no se puede saber antes.

### Diferencias con Windows

La suma de lo analizado casi nunca coincide al byte con lo que Windows dice que está ocupado, y es normal:

- **Lo analizado suma más.** Hay archivos que comparten el mismo espacio del disco: Windows guarda una sola copia y la
  enseña en varias carpetas (pasa mucho con los componentes de Windows y con algunas herramientas de desarrollo). Otros
  están en la nube y solo ocupan cuando los abres. Spacewise suma cada archivo donde aparece; Windows cuenta lo que ocupa
  de verdad. El Resumen lo avisa con la frase «Lo analizado suma … más de lo que cuenta Windows».
- **Windows cuenta más.** Son carpetas del sistema y de otras cuentas que tu usuario no puede abrir, más lo que Windows
  reserva para sí. Salen como **Sistema y no contabilizado**. [Analizar como administrador](#analizar-como-administrador)
  incluye esas carpetas.

No falta ni sobra nada en tu disco: son dos formas de contar.

### Análisis guardados

Al terminar un análisis, Spacewise lo guarda en tu equipo, uno por disco. La próxima vez que abras la app, el Resumen de
ese disco enseña su último análisis con su fecha, y **Explorar** puede abrir su mapa.

Un análisis guardado es para mirar, no para limpiar: desde entonces los archivos pueden haber cambiado. Para limpiar,
pulsa **Analizar ahora**.

Mientras la app sigue abierta, los análisis hechos en ella quedan en memoria: puedes ir de un disco a otro y volver sin
esperar, y siguen valiendo para limpiar. Con discos enormes, el más antiguo puede tener que abrirse otra vez.

### Analizar como administrador

La flecha junto a **Analizar ahora** abre **Analizar como administrador…**. Lee el índice de archivos de la unidad en
lugar de recorrer carpeta por carpeta, y Windows te pide permiso antes. Además incluye las carpetas que tu usuario no
puede leer, y suele ser más rápido. Si el índice de una unidad no se puede leer, Spacewise hace el análisis normal.

El siguiente análisis como administrador de esa unidad lee solo lo que cambió desde el anterior, mientras Windows
conserve el registro de esos cambios; si no, vuelve a leer el índice entero.

Mientras lee el índice de una unidad grande, el programa que trabaja como administrador puede usar varios cientos de MB
de memoria (unos 770 MB con siete millones de archivos); los devuelve al terminar.

Si la carpeta donde está Spacewise admite escritura de otras cuentas del equipo (por ejemplo `D:\Herramientas` en muchos
equipos, una carpeta compartida o una USB en exFAT), la opción sale apagada y lo explica: desde ahí Spacewise no pide
permisos de administrador, para que nadie más pueda cambiar el programa que los recibiría. Mueve Spacewise a una carpeta
solo tuya, por ejemplo dentro de tu carpeta de usuario; la versión instalada ya está en una.

Si tienes Windows Sandbox o contenedores de Windows, sus capas (`C:\ProgramData\Microsoft\Windows\Containers\Layers` y
`BaseImages`) solo se miden así. El análisis normal no entra en ellas, porque abrirlas hace que Windows acumule memoria
hasta que reinicias, y salen en «Sistema y no contabilizado».

### Nube

Si un disco guarda la caché de Google Drive, el Resumen dice cuánto ocupa y cómo reducirla. La caché no se toca desde
Spacewise. En las carpetas de OneDrive que lo permiten, **Liberar espacio (sigue en la nube)** deja el contenido solo en
internet: los archivos siguen apareciendo y se descargan al abrirlos.

Al elegir **Google Drive** a la izquierda ves lo que ocupa en este equipo. El mapa separa lo que suman los archivos que
enseña Google Drive, lo usado según Windows (que suele ser toda tu cuenta de Google) y lo descargado aquí. **Ver el mapa** enseña sus carpetas por tamaño
leyendo solo nombres y tamaños, sin descargar nada; desde ahí no se limpia. **Abrir en Google** abre el almacenamiento de
tu cuenta en el navegador.

## 4. Explorar

**Explorar** te deja ver, carpeta por carpeta, qué ocupa más. Necesitas un análisis del disco; si solo hay uno guardado,
pulsa **Abrir el mapa guardado**.

- Elige entre **Mosaico** y **Anillos**.
- **Un clic selecciona y doble clic entra.** Con el teclado, las flechas se mueven, Espacio selecciona, Intro entra y
  Retroceso sube un nivel. Arriba, la ruta te lleva a cualquier nivel anterior.
- El panel de la derecha habla de lo seleccionado: tamaño, ruta, qué categorías hay dentro y sus carpetas de mayor a
  menor. Si la carpeta tiene algo que limpiar, ahí está **Añadir a la limpieza**.
- **Copiar ruta**, junto a la ruta, la copia para pegarla en el Explorador de archivos o en una consola.
- Lo demasiado pequeño para dibujarlo va junto, como «N elementos pequeños».
- El candado marca lo protegido: Spacewise no lo toca.

### Duplicados

**Duplicados** tiene su propia sección en la barra de la izquierda. Encuentra archivos con el mismo contenido en el disco
elegido. Cada grupo sale cerrado, con el nombre del archivo, cuántas copias hay y cuánto se libera; ábrelo para ver dónde
está cada copia y marcar las que sobran. No se toca nada hasta que eliges y confirmas, siempre queda al menos una copia y
lo elegido va a la Papelera. Hace falta un análisis hecho ahora.

## 5. Limpieza

Para limpiar hace falta un análisis hecho desde que abriste la app. Si no lo hay, la pantalla te lo dice y ofrece
**Analizar ahora**.

### Elegir qué limpiar

Cada fila es una limpieza, con lo que pasa si la haces y su tamaño. Si abarca varias carpetas, al desplegarla puedes
quitar algunas. Están en grupos:

- **Se vuelve a crear solo:** los programas lo crean otra vez cuando lo necesitan. Viene marcado. En **Archivos temporales del usuario** se conserva lo creado o cambiado en las últimas 24 horas.
- **Míralo antes:** puede que todavía te haga falta. Lo marcas tú.
- **Papelera:** lo que ya borraste y sigue ocupando espacio.
- **Necesita administrador:** se limpia aparte (ver [más abajo](#limpiar-como-administrador)).
- **Para hacer a mano:** Spacewise no ejecuta nada; te da el comando oficial con un botón **Copiar**, o **Abrir
  Configuración** para ir a la pantalla de Windows que corresponde.
- **Protegido:** solo se mide.

Las limpiezas que usa una herramienta (npm, pnpm, uv…) dicen ya aquí si Spacewise la ejecuta sola, porque está
verificada, o por qué no: falta tu permiso (con **Dar permiso a…** en la misma fila), no es de fiar, un archivo de
configuración la bloquea o no está instalada. Lo que no se puede hacer queda sin casilla y no cuenta en la cifra.

Abajo ves cuántas has elegido y cuánto suman. Pulsa **Continuar**.

### Revisar y limpiar

La pantalla **Esto es lo que se va a limpiar** enseña la lista exacta. Todavía no se borró nada.

- Arriba, dos cifras separadas: lo que **Va a la Papelera** y lo que **Se libera al confirmar**.
- **Ver archivos** abre la lista de archivos de una limpieza, por carpetas y con buscador. Si uno no aporta espacio, dice
  por qué: protegido, solo en la nube o compartido con otra carpeta. Cuando limpia una herramienta no hay lista, porque
  es ella quien decide qué sobra.
- Una limpieza que hace una herramienta se queda fuera, con su motivo, si dentro de su carpeta hay algo que excluiste: la
  herramienta vacía la carpeta entera y no sabría respetarlo. Si dentro hay un lugar protegido (una carpeta personal o de
  la nube), esa limpieza no se ofrece.
- **Detalles** enseña cómo se limpia, las carpetas y, si usa una herramienta, el **comando exacto**.
- **Quitar** deja fuera una limpieza, y **Volver a elegir** conserva lo que tenías marcado.
- **Simular sin borrar** comprueba todo sin cambiar nada.

El botón que limpia dice lo que va a pasar, por ejemplo «Mover 5,5 GB a la Papelera».

Mientras limpia ves el avance y una lista de lo que ya terminó, con lo que liberó cada paso. **Detener** corta al
momento la herramienta que esté en marcha; si está moviendo una carpeta, termina esa carpeta, y no empieza lo demás. Si
una herramienta se queda esperando porque otro programa usa su caché (por ejemplo uv con otros programas de uv
abiertos), Spacewise la corta a los pocos segundos y te dice que estaba en uso. Si cierras la ventana mientras limpia, Spacewise pregunta antes: **Seguir limpiando** o **Parar y cerrar**. Una limpieza de administrador que ya empezó termina sola.

El título, los tiempos, la barra de avance y **Detener** se quedan siempre arriba; solo se desplaza la lista.

Cuando limpia una herramienta, la **vista de terminal** enseña su comando y lo que responde. Si trabaja sin escribir
nada, dice cuánto lleva y cuánto espacio va liberando; la de uv puede tardar varios minutos. Si la paras a medias, el
resultado dice lo que liberó hasta entonces. Puedes irte a otra
pantalla: un aviso arriba te dice cómo va y te deja volver.

### El resultado

Al terminar ves el espacio que de verdad se ganó, medido en el disco, y lo que está en la Papelera, que **sigue ocupando
espacio hasta que la vacíes**. Lo que no se pudo limpiar sale primero, con el motivo en claro y **Reintentar lo que
falló**. Si una carpeta se limpió solo en parte, por ejemplo porque un programa la estaba usando, lo dice y cuenta
únicamente lo que se fue.

### Papelera y borrado definitivo

- Lo normal es que lo que limpia Spacewise vaya a la Papelera, y desde ahí se puede restaurar. Lo que limpian las herramientas y las limpiezas de administrador, no.
- **Vaciar la Papelera…** borra **todo** lo que haya en la Papelera de **ese disco**, no solo lo que movió Spacewise. Las
  de los demás discos no se tocan. Primero te dice cuánto hay y después Windows pide la confirmación final. Si entretanto
  llegó algo más a la Papelera, no borra nada y te avisa.
- La Papelera de cada disco tiene un tope. Si algo por sí solo no cabe, no se borra en silencio: queda en su sitio. Si
  lo que mandas entre todo pasa del tope, Windows borra para siempre lo que no quepa, sin avisar; por eso la pantalla de
  revisar lo dice antes y te ofrece borrarlo para siempre a sabiendas o mandar menos. Si aun así pasa, el resultado lo
  dice borrado para siempre, no «en la Papelera».
- Solo en unas pocas limpiezas seguras aparece **Borrar para siempre, sin Papelera**, dentro de **Detalles**. Pide
  confirmarlo en la app y después en un cuadro de Windows que la app no puede pulsar por ti.

### Limpiar como administrador

Lo que pertenece a Windows (sus temporales, las descargas de Windows Update ya instaladas, los informes de errores, la
instalación anterior…) está en **Necesita administrador**, siempre sin marcar.

1. Marca lo que quieras y pulsa **Limpiar como administrador…**. Cada una de estas limpiezas va entera: no se pueden
   dejar carpetas fuera.
2. Confirma la lista. **Nada de esto pasa por la Papelera**: no se puede deshacer. Lo más delicado (la hibernación y el
   almacén de componentes de Windows) pide además marcar una casilla, y se hace con la herramienta oficial de Windows.
3. Windows muestra su propio aviso para `spacewise-helper.exe`, un programa pequeño que va junto a la app. Mientras no
   haya firma de pago, dirá «Editor desconocido». Si dices que no, no se hace nada.

El ayudante se cierra solo al acabar, o tras un minuto sin trabajo: no queda ningún servicio ni tarea con permisos de
administrador. Si en el aviso de Windows tienes que escribir la contraseña de **otra** cuenta, la acción no se hará: el
ayudante solo atiende a la cuenta que abrió Spacewise.

### Herramientas externas y permisos

Algunas limpiezas usan un programa oficial (por ejemplo npm, pip o uv). Spacewise lo ejecuta con argumentos fijos, sin
pasar por una shell, y antes lo **verifica** (firma y versión):

- **Herramienta verificada:** se ejecuta con normalidad.
- **Falta tu permiso:** el programa parece el verdadero, pero no es una versión que la app conozca. La limpieza queda
  fuera hasta que pulses **Dar permiso a…** y confirmes en el cuadro de Windows. El permiso vale solo para ese archivo
  exacto, y se retira en **Ajustes → Qué se limpia → Herramientas permitidas**.
- **No confiable o sin verificar:** no se ejecuta nunca. Pasa si la firma no es válida, si el publicador no es el
  esperado o si los ficheros no cuadran con la versión conocida.

Tres casos que conviene entender:

- **`cargo-cache` instalado con `cargo install`** siempre pide permiso. Es normal: se compila en tu equipo, sin firma ni
  un hash publicado que Spacewise pueda conocer de antemano. En las limpiezas programadas, que corren sin nadie delante,
  se salta.
- **Shims de corepack.** Si `pnpm` o `yarn` son envoltorios (shims) que instala corepack, Spacewise no lanza corepack:
  busca el paquete real en la caché de corepack y verifica ese.
- **Revocación sin comprobar.** La firma parece válida, pero Spacewise no pudo saber si el certificado fue revocado (solo
  mira la caché local de Windows, sin conectarse). En ese caso también pide tu permiso.

### Historial

**Historial** enseña cómo se ha ido llenando el disco y cada limpieza. Arriba, un gráfico con una columna por limpieza separa lo ya liberado (verde) de lo que fue a la Papelera
(azul): pulsa una para abrirla. Dentro, cada cosa tiene su barra, de mayor a menor, con lo que se limpió y lo que no, y por qué.
Cada barra se abre para ver sus rutas. Qué carpetas crecieron o menguaron está en el
[Resumen](#3-primer-análisis-y-pantalla-resumen).

**Exportar registro…** guarda el registro completo en un archivo.

Lo que Spacewise movió a la Papelera se restaura como cualquier archivo borrado: pulsa **Abrir la Papelera**, busca el
elemento y elige «Restaurar». Si ya la vaciaste, no se puede. El registro está en tu carpeta de datos
(`<datos>\operations\`, ver [la línea de comandos](#9-la-línea-de-comandos-spacewise-cli)) y se rota al llegar a 10 MB,
con un máximo de 5 ficheros.

## 6. Limpieza programada

Está en **Limpieza**, con el botón **Programar…**. **Spacewise no queda abierto**: es Windows quien lanza la limpieza a la
hora elegida, solo con tu usuario y sin administrador. Necesita la versión instalada, o la portable en las condiciones
que explica [Versión portable](#versión-portable).

Una tarea es para el disco elegido. Pulsa **Nueva tarea** y elige:

- la **Frecuencia** (**Cada día** o **Días elegidos**) y la **Hora**;
- el **Modo**: **Solo analizar y avisar** (no mueve nada) o **Limpiar** (envía los archivos a la Papelera; lo que limpia una herramienta no pasa por ella). Al guardar
  una tarea que limpia, Windows te pide confirmarlo en una ventana aparte, cada vez que la guardas;
- **Qué puede limpiar**, entre lo seguro. Antes hay que analizar el disco. Lo que usa una herramienta externa solo se
  ejecuta si queda verificada en ese momento.

Al guardar, la tarea **aprueba lo que la vista previa muestra en ese momento**. Cuando se ejecuta solo limpia eso: lo nuevo
o lo que esté en otra carpeta se salta y se avisa. Puedes **Editar** o **Borrar** una tarea.

**Si va a mover demasiado.** Una limpieza que va a mover mucho más de lo habitual se salta. En **Ajustar** cambias cuántas
**veces lo habitual** se admiten, el **mínimo en GB** y con cuántas **limpiezas se compara**. Solo se salta si pasa las
dos cosas: ese número de veces y además el mínimo.

**Último resultado.** Cada tarea enseña su **Última ejecución**, con cuánto se movió a la Papelera o se podría liberar, y
el motivo si no se hizo. Si una carpeta estaba en uso y se limpió solo en parte, cuenta lo que de verdad se movió. Al
abrir la app, un aviso te enseña el resultado que no hayas visto.

## 7. Ajustes

Todo está en una sola pantalla. Los accesos de la izquierda llevan a cada grupo.

**General**

- **Idioma:** Español, English, Português (de Brasil), Français o Italiano. La primera vez usa el de Windows, o inglés si no está en la lista.
- **Tema:** Sistema (por defecto, sigue el modo claro u oscuro de Windows), Claro u Oscuro.
- **Color de acento:** el de los enlaces, lo que está elegido y el tono de toda la ventana. Puede ser el verde de Spacewise o el que tengas en Windows.
- **Fondo de la ventana:** **Sólido**, **Mica** o **Acrílico**. Mica toma los colores de tu fondo de pantalla y
  acrílico deja ver borroso lo que hay detrás, en la barra lateral y la de título; el contenido sigue sobre un fondo liso, para que se lea bien. Hace falta Windows 11 22H2 y
  tener encendidos los efectos de transparencia de Windows; si no, se queda el sólido y te dice por qué.
- **Patrones además del color:** añade rayas y puntos a las barras y al mapa, para distinguirlos sin depender del color.
  Con un tema de contraste de Windows están siempre puestos.

**Qué se limpia**

- **Carpetas que no se tocan:** se miden, pero Spacewise nunca las propone para limpiar ni las borra.
- **Herramientas permitidas:** los programas a los que diste permiso, con **Retirar permiso**.
- **Limpieza programada:** un enlace a su pantalla, en Limpieza.

Las carpetas de proyectos y de Steam se detectan solas. Si Steam o tus herramientas de desarrollo están instalados y no se
encuentra su carpeta, **Limpieza** lo avisa con el botón **Elegir carpeta**.

**Privacidad**

- **Enviar informes de error:** **Preguntar**, **Siempre** o **Nunca**, y qué se envía. Ver
  [Privacidad, problemas y reportes](#10-privacidad-problemas-y-reportes).
- **Buscar actualizaciones al abrir la app:** ver [Actualizaciones](#8-actualizaciones).

**Avanzado**

- **Tamaño que se muestra:** «En disco» (lo que ocupa de verdad) o «Lógico» (la suma de los bytes de cada archivo).
- **Modo experto:** permite enviar a la Papelera, desde Explorar, carpetas personales que normalmente están protegidas
  (Documentos, Imágenes, Descargas…). Cada orden vuelve a preguntar, y se apaga al cerrar la app.
- **Análisis guardados:** cuántos hay y cuánto ocupan, con **Borrar análisis…**. No toca nada de tus discos.
- **Borrar datos locales…:** borra las preferencias, las carpetas que no se tocan, los permisos, los análisis guardados,
  el historial y el registro de operaciones. También quita las tareas programadas de Spacewise en Windows; la portable,
  solo las que lanzan esa misma copia. **No borra** lo que ya enviaste a la Papelera ni desinstala el programa.

## 8. Actualizaciones

En **Ajustes → Privacidad**, «Buscar actualizaciones al abrir la app» se enciende o se apaga a tu gusto, y **Buscar ahora**
lo comprueba en el momento; también puedes hacerlo desde **Acerca de**. Apagado, la app no busca nada por su cuenta. **Nunca se instala nada sin tu confirmación**: si hay una versión
nueva ves sus novedades y eliges **Instalar** o **Ahora no**. Cada actualización va firmada y la app rechaza las que no
cuadren.

La versión portable puede descargar la nueva y aplicarla la próxima vez que abras Spacewise, también solo si lo confirmas
(ver [Versión portable](#versión-portable)).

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
| `spacewise-cli scan C:` | Analiza un disco o carpeta, solo lectura. Escribe un informe en JSON. `--top 10` cambia cuántos elementos grandes lista (20 por defecto). |
| `spacewise-cli plan C:` | Analiza y guarda un plan de limpieza con los candidatos seguros. Da un identificador del plan. |
| `spacewise-cli clean <id-del-plan>` | Ejecuta ese plan guardado (a la Papelera). Con `--dry-run` solo cuenta lo que haría, sin tocar nada. |
| `spacewise-cli clean --task <id>` | Ejecuta una tarea programada. Es lo que lanza Windows; normalmente no lo usas tú. |
| `spacewise-cli bench <disco>` | Mide un análisis completo, solo lectura. **Imprime su resultado en JSON** al adjuntarse a la consola. |
| `spacewise-cli wait-idle` | Espera a que no haya otro `spacewise-cli` en marcha (`--timeout <segundos>`, 60 por defecto; `--kill-on-timeout` termina esos procesos al vencer el plazo). Lo usa el instalador. |
| `spacewise-cli tasks remove-all` | Borra las tareas programadas de esta copia de Spacewise (las de una copia portable se quedan). Lo usa el desinstalador. Solo en la versión instalada: la portable lo rechaza. |
| `spacewise-cli data clear --yes` | Borra lo que guarda la app (ajustes, historial, registro y análisis). Lo usa el desinstalador cuando marcas la casilla de borrar los datos. Solo en la versión instalada: la portable lo rechaza. |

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

**Privacidad.** Sin telemetría. De tu equipo solo sale la comprobación de actualizaciones, que se puede apagar, y un
informe de error si lo permites. Todo lo demás se queda en tu PC. Detalle en [Privacidad](privacy.es.md).

**Si Spacewise falla de golpe**, al volver a abrirlo (o en el momento, si sigue abierto) un aviso lo cuenta y pregunta si
quieres enviar el error para que se arregle: **No enviar nunca**, **Solo esta vez** o **Enviar siempre**. **Ver todo lo que
se envía** enseña el texto exacto. No lleva rutas, nombres de archivos ni quién eres, y se publica en la página de
Spacewise en GitHub. Cerrar el aviso sin elegir no envía nada.

**Solución de problemas**

- **El antivirus se queja o bloquea algo.** Spacewise mueve archivos y usa un instalador sin firma de pago, y
  algunos antivirus lo miran con recelo. Comprueba el hash de tu descarga con la [guía de firma](signing.es.md)
  y, si coincide, añade la carpeta del programa a las excepciones de tu antivirus.
- **Avisos de la nube.** Los archivos de OneDrive u otras nubes que no están descargados cuentan como 0 bytes
  locales, y Spacewise no los toca ni los descarga. Liberar espacio de esos archivos se hace desde el propio
  programa de la nube.
- **La versión portable no arranca.** Casi siempre es porque no puede escribir en su carpeta `data`. Muévela a una
  carpeta de tu perfil, como `C:\Users\usuario\Apps\Spacewise`.
- **«Hay otra limpieza en curso».** Solo puede haber una limpieza a la vez; espera a que termine.

**Reportar un fallo o proponer una idea.** En **Acerca de**, **Informar de un error** y **Proponer una idea** abren GitHub con
el formulario empezado; hace falta una cuenta. También puedes abrir un asunto a mano en [GitHub Issues de `ZahiriNatZuke/spacewise`](https://github.com/ZahiriNatZuke/spacewise/issues).
Cuenta qué hacías, qué esperabas y qué pasó, sin rutas ni datos personales. Si el fallo es de **seguridad**, no lo
publiques: usa los Security Advisories de GitHub como explica [SECURITY.es.md](../SECURITY.es.md).

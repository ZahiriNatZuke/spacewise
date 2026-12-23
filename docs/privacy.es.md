# Privacidad de Spacewise

> Versión en inglés: [privacy.en.md](privacy.en.md). Las dos dicen lo mismo.

Spacewise está hecho para funcionar en tu equipo y no enviar tus datos a nadie. Esta página explica qué datos
toca la app, dónde se guardan y qué sale de tu equipo.

## Resumen

- **Sin telemetría.** La app no envía estadísticas de uso ni rutas de tus archivos.
- **Dos conexiones de red, y las dos las decides tú:** la comprobación de actualizaciones, que se puede apagar, y los
  informes de error, que no salen sin tu permiso. Con la primera apagada y la segunda en «Nunca», la app no abre ninguna
  conexión.
- **Tus datos se quedan en tu equipo**, en una carpeta de tu perfil de usuario.
- **Puedes borrarlos** desde Ajustes, con «Borrar datos locales».

## Qué datos guarda Spacewise

Todo se guarda en `%LOCALAPPDATA%\Spacewise\` (por ejemplo, `C:\Users\user\AppData\Local\Spacewise\`):

| Dato | Para qué sirve | Dónde | Cuánto dura |
|---|---|---|---|
| Preferencias (incluidas las carpetas que no se tocan) | Recordar tus ajustes y qué rutas no se proponen nunca para limpiar | `%LOCALAPPDATA%\Spacewise\` | Hasta que las cambies o borres los datos |
| Escaneos guardados (uno por disco) | Mostrar el último escaneo de cada disco al abrir la app y explorarlo sin volver a escanear | `%LOCALAPPDATA%\Spacewise\scans\` | Hasta el siguiente escaneo completo de ese disco o hasta borrarlos |
| Historial de escaneos | Dibujar el espacio usado de cada unidad a lo largo del tiempo y decir qué carpetas crecieron | `%LOCALAPPDATA%\Spacewise\history\` (un archivo por unidad) | Los 30 últimos escaneos por unidad, o hasta borrarlo |
| Herramientas permitidas | Recordar a qué programas diste permiso: ruta, huella SHA-256 y fecha | `%LOCALAPPDATA%\Spacewise\` | Hasta que retires el permiso o borres los datos |
| Registro de operaciones | Saber qué se envió a la Papelera o se borró, y poder restaurar | `%LOCALAPPDATA%\Spacewise\` | Hasta borrarlo; rota por tamaño |
| Informes de error sin enviar | Enseñarte qué falló y preguntarte si se envía | `%LOCALAPPDATA%\Spacewise\reports\` | Hasta que respondas; 5 como mucho |
| Limpiezas programadas: tus tareas, sus resultados e historial, y la lista que aprobaste en cada una | Ejecutar solo lo que aprobaste y enseñar qué pasó | `%LOCALAPPDATA%\Spacewise\scheduled\` | Hasta que borres los datos; los 5 últimos resultados de cada tarea |
| Diagnóstico de la app (`spacewise.log`) | Ayudar a encontrar errores | `%LOCALAPPDATA%\Spacewise\logs\` | Rota: 10 MB por fichero, 5 ficheros |
| Diagnóstico del CLI (`spacewise-cli.log`) | Lo mismo, para la línea de comandos | `%LOCALAPPDATA%\Spacewise\logs\` | Rota: 10 MB por fichero, 5 ficheros |

Notas sobre esos datos:

- **El escaneo guardado de cada disco guarda los nombres de sus carpetas y archivos**, con sus tamaños, categorías y
  atributos de nube, para que el Resumen y Explorar enseñen el último escaneo con la app cerrada. Nunca guarda lo que
  hay dentro de los archivos y nunca sale de tu equipo. Es un fichero comprimido por disco
  (`<serial-del-volumen>.sws`) que se comprueba con un SHA-256 al leerlo: si está dañado o alterado, se descarta. Un
  escaneo cancelado o fallido deja intacto el anterior.
- **Puedes borrar los escaneos guardados** desde Ajustes, en **Avanzado → Análisis guardados**, que también dice cuánto ocupan.
  «Borrar datos locales» también los borra.
- **La versión 0.2.1 guardaba un mapa de carpetas grandes** en el almacenamiento de la ventana de la app. La 0.3.0 lo
  borra al arrancar.
- **El historial de escaneos guarda, por cada escaneo completo, la fecha, la capacidad y el espacio usado de la
  unidad, los bytes por categoría y el tamaño de las carpetas de 1 MiB o más hasta tres niveles bajo la raíz**, con su
  ruta relativa (por ejemplo `Users\user\Downloads`). Nunca guarda nombres de archivos. Al leerlo se valida entero;
  si no es válido no se muestra y el siguiente escaneo empieza uno nuevo. «Borrar datos locales» lo elimina.
- **Las rutas de tus archivos aparecen en el registro de operaciones**, porque sin ellas no se puede restaurar
  nada. Ese registro nunca sale de tu equipo.
- **Las limpiezas programadas también guardan rutas:** la lista aprobada de una tarea lleva la ruta de cada elemento
  que aprobaste. Se queda en `scheduled\` y nunca sale de tu equipo. «Borrar datos locales» la elimina.
- **Los logs de diagnóstico se sanean antes de escribirse**: se sustituyen tu nombre de usuario, el nombre del
  equipo y el dominio, y lo que parece un token o un secreto se oculta. Aun así, revísalos antes de compartirlos.
- **Los datos no contienen contraseñas ni claves.** Si encuentras uno, repórtalo como se explica en
  [SECURITY.es.md](../SECURITY.es.md).

## Versión portable

Si la app está en modo portable (un fichero llamado `portable` junto al `.exe`), los datos van a una carpeta
`data\` al lado del programa, en lugar de `%LOCALAPPDATA%\Spacewise\`. Esa carpeta tiene sus propios permisos,
que limitan el acceso a tu usuario. La portable arranca desde cualquier carpeta; si `data\` no se puede proteger (por ejemplo en una USB FAT32 o exFAT, o si otras cuentas pueden escribir ahí), sigue funcionando sin esa protección y deja un aviso en el log.

## Conexiones de red

La app abre dos conexiones: la comprobación de actualizaciones y, si lo permites, el envío de informes de error. El mapa de Google Drive lee nombres y tamaños de la
unidad que crea el programa de Google en tu equipo: no descarga tus archivos ni se conecta por su cuenta. **Abrir en
Google** y los enlaces de **Acerca de** abren una página en tu navegador, y solo cuando los pulsas. Los de **Informar de
un error** y **Proponer una idea** llevan en la dirección la versión de Spacewise y la de Windows, para rellenar el
formulario; no se publica nada hasta que tú lo envías en GitHub.

### Actualizaciones

- Va a **GitHub Releases** (`github.com` y el dominio donde GitHub sirve los ficheros).
- Se hace **al arrancar**, en segundo plano, si las actualizaciones están activadas (lo están por defecto).
- **No envía identificadores** del equipo ni del usuario.
- **Si hay una versión nueva, la app te avisa y pregunta antes** de descargar o instalar nada. Nunca instala sin tu
  confirmación.
- Un fallo de red en esa comprobación no muestra ningún error que te bloquee.

Para apagarla: abre **Ajustes → Privacidad** y desactiva la comprobación de actualizaciones.

### Informes de error

Si Spacewise falla de golpe, guarda un informe en tu equipo y, la primera vez, te pregunta qué hacer: **No enviar nunca**,
**Solo esta vez** o **Enviar siempre**. Antes de responder puedes ver el texto exacto que saldría. Lo cambias cuando quieras
en **Ajustes → Privacidad**.

- **Qué lleva, y nada más:** la versión de Spacewise y si es instalada o portable, la compilación de Windows, el tipo de
  procesador, el idioma de la app, qué parte del programa falló, un mensaje fijo del propio programa y un número al azar
  que solo sirve para no contar dos veces el mismo informe.
- **Qué no lleva nunca:** rutas, nombres de archivos o carpetas, tu nombre de usuario, el nombre del equipo, ni un
  identificador que una un informe con otro. Si el mensaje del error pudiera contener algo así, se cambia por «message
  omitted» antes de guardarlo.
- **Adónde va:** a un servicio pequeño del proyecto, alojado en Cloudflare (`spacewise-reports.kernelshift.tech`), que lo publica como un asunto
  en la página **pública** de Spacewise en GitHub. El servicio no guarda tu dirección IP ni lleva registro de las
  peticiones; Cloudflare, como cualquier servidor, la ve al recibir la conexión y la usa para limitar el abuso. Su código
  está en `services/reports/` del repositorio.
- **Si no hay red**, se vuelve a intentar una sola vez, en el siguiente arranque, y luego se borra.
- **«Nunca» borra** lo que estuviera pendiente y deja de guardar informes.

Las propias conexiones de WebView2 (el motor de la ventana de la app), como las de SmartScreen o la comprobación
de componentes, se desactivan desde la configuración de la app.

## Permisos

Spacewise funciona sin permisos de administrador. Solo cuando pides una limpieza o un análisis que los necesita, Windows
te pregunta y, si aceptas, trabaja un programa aparte (`spacewise-helper.exe`) que se cierra al terminar. Ese programa no
envía nada: solo habla con la app, dentro de tu equipo.

Un análisis como administrador lee el índice de archivos de toda la unidad, así que también ve los nombres y tamaños de
los archivos de otras cuentas de este equipo. Esos nombres se guardan con el análisis, dentro de tus datos de Spacewise,
igual que el resto; nunca su contenido, y nada sale del equipo. Si no quieres guardarlos, usa el análisis normal.

## Cómo borrar tus datos

1. Abre **Ajustes**, entra en **Avanzado** y pulsa **Borrar datos locales…**.
2. Confirma en el diálogo **¿Borrar los datos locales?** con el botón **Borrar**. El mismo
   diálogo dice qué pasa con las tareas programadas de Spacewise en Windows: la versión instalada las quita, y la portable
   solo quita las que lanzan esa misma copia.
3. Para quitar la app del todo, desinstálala desde «Aplicaciones» de Windows. La desinstalación también quita
   sus tareas programadas del usuario; si además marcas la casilla de borrar los datos de la app, la versión instalada
   vacía `%LOCALAPPDATA%\Spacewise\`.

## Lo que no hacemos

- No vendemos ni compartimos datos.
- No cargamos tus archivos a ningún servicio.

## Preguntas

Si algo de esta página no coincide con lo que ves en la app, es un fallo de la documentación o de la app. Abre un
informe privado como indica [SECURITY.es.md](../SECURITY.es.md) si es un problema de seguridad, o un issue normal si
no lo es.

# Privacidad de Spacewise

> Versión en inglés: [privacy.en.md](privacy.en.md). Las dos dicen lo mismo.

Spacewise está hecho para funcionar en tu equipo y no enviar tus datos a nadie. Esta página explica qué datos
toca la app, dónde se guardan y qué sale de tu equipo.

## Resumen

- **Sin telemetría.** La app no envía estadísticas de uso, informes de fallos ni rutas de tus archivos.
- **Una sola conexión de red:** la comprobación de actualizaciones contra GitHub Releases. Puedes apagarla en
  Ajustes; apagada, la app no abre ninguna conexión.
- **Tus datos se quedan en tu equipo**, en una carpeta de tu perfil de usuario.
- **Puedes borrarlos** desde Ajustes, con «Borrar datos locales».

## Qué datos guarda Spacewise

Todo se guarda en `%LOCALAPPDATA%\Spacewise\` (por ejemplo, `C:\Users\user\AppData\Local\Spacewise\`):

| Dato | Para qué sirve | Dónde | Cuánto dura |
|---|---|---|---|
| Preferencias | Recordar tus ajustes | `%LOCALAPPDATA%\Spacewise\` | Hasta que las cambies o borres los datos |
| Último escaneo | Mostrar el resultado sin volver a escanear | `%LOCALAPPDATA%\Spacewise\` | Hasta el siguiente escaneo o hasta borrarlo |
| Registro de operaciones | Saber qué se envió a la Papelera o se borró, y poder restaurar | `%LOCALAPPDATA%\Spacewise\` | Hasta borrarlo; rota por tamaño |
| Diagnóstico de la app (`spacewise.log`) | Ayudar a encontrar errores | `%LOCALAPPDATA%\Spacewise\logs\` | Rota: 10 MB por fichero, 5 ficheros |
| Diagnóstico del CLI (`spacewise-cli.log`) | Lo mismo, para la línea de comandos | `%LOCALAPPDATA%\Spacewise\logs\` | Rota: 10 MB por fichero, 5 ficheros |

Notas sobre esos datos:

- **Las rutas de tus archivos aparecen en el registro de operaciones**, porque sin ellas no se puede restaurar
  nada. Ese registro nunca sale de tu equipo.
- **Los logs de diagnóstico se sanean antes de escribirse**: se sustituyen tu nombre de usuario, el nombre del
  equipo y el dominio, y lo que parece un token o un secreto se oculta. Aun así, revísalos antes de compartirlos.
- **Los datos no contienen contraseñas ni claves.** Si encuentras uno, repórtalo como se explica en
  [SECURITY.es.md](../SECURITY.es.md).

## Versión portable

Si la app está en modo portable (un fichero llamado `portable` junto al `.exe`), los datos van a una carpeta
`data\` al lado del programa, en lugar de `%LOCALAPPDATA%\Spacewise\`. Esa carpeta tiene sus propios permisos,
que limitan el acceso a tu usuario. La carpeta del programa no puede ser escribible por otros usuarios: si lo es, la app se niega a
arrancar en modo portable. Ponla dentro de tu perfil de usuario (por ejemplo `C:\Users\user\Spacewise`), no en
la raíz de una unidad ni en una carpeta compartida.

## Conexiones de red

La app solo abre una conexión: la comprobación de actualizaciones.

- Va a **GitHub Releases** (`github.com` y el dominio donde GitHub sirve los ficheros).
- Se hace **al arrancar**, en segundo plano, si las actualizaciones están activadas (lo están por defecto).
- **No envía identificadores** del equipo ni del usuario.
- **Si hay una versión nueva, la app te avisa y pregunta antes** de descargar o instalar nada. Nunca instala sin tu
  confirmación.
- Un fallo de red en esa comprobación no muestra ningún error que te bloquee.

Para apagarla: abre Ajustes y desactiva la comprobación de actualizaciones. Con eso, la app no hace ninguna
petición de red.

Las propias conexiones de WebView2 (el motor de la ventana de la app), como las de SmartScreen o la comprobación
de componentes, se desactivan desde la configuración de la app.

## Permisos

Spacewise no necesita permisos de administrador. Algunas zonas del sistema solo se pueden leer con administrador;
en ese caso la app lo indica como información y no intenta saltarse el permiso.

## Cómo borrar tus datos

1. Abre **Ajustes** y elige **Borrar datos locales**.
2. Confirma el diálogo. Si tienes tareas programadas activas de Spacewise, el mismo diálogo te avisa de que
   también se borran: esas tareas son las del Programador de tareas de tu usuario (carpeta `\Spacewise\<SID>\`).
3. Para quitar la app del todo, desinstálala desde «Aplicaciones» de Windows. La desinstalación también quita
   sus tareas programadas del usuario.

<!-- TODO(T36): pendiente de la UI: confirmar el texto exacto del diálogo y la ruta de Ajustes cuando T28-T33 estén hechas -->

## Lo que no hacemos

- No vendemos ni compartimos datos.
- No cargamos tus archivos a ningún servicio.

## Preguntas

Si algo de esta página no coincide con lo que ves en la app, es un fallo de la documentación o de la app. Abre un
informe privado como indica [SECURITY.es.md](../SECURITY.es.md) si es un problema de seguridad, o un issue normal si
no lo es.

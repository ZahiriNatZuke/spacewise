# Guía de usuario de Spacewise

> English version: [guide.en.md](guide.en.md). Las dos versiones dicen lo mismo; si no coinciden, manda esta.

Esta guía explica qué hace Spacewise, qué borra y qué no, cómo deshacer una limpieza y cómo usar la versión
portable. Describe el comportamiento según la especificación; la interfaz puede cambiar un poco antes de la
primera versión.

<!-- TODO(T36): pendiente de la UI (T28-T33). Las pantallas, botones y textos de la interfaz de esta guía se describen
según la especificación y hay que revisarlos contra la app cuando esté terminada. -->


## Índice

1. [Antes de empezar](#1-antes-de-empezar)
2. [Analizar el disco](#2-analizar-el-disco)
3. [Zonas protegidas y unidades extraíbles](#3-zonas-protegidas-y-unidades-extraíbles)
4. [Limpiar: la Papelera por defecto](#4-limpiar-la-papelera-por-defecto)
5. [Restaurar lo que se envió a la Papelera](#5-restaurar-lo-que-se-envió-a-la-papelera)
6. [Borrado definitivo](#6-borrado-definitivo)
7. [Reglas de solo guía e informativas](#7-reglas-de-solo-guía-e-informativas)
8. [Herramientas oficiales (npm, pip, uv y otras)](#8-herramientas-oficiales-npm-pip-uv-y-otras)
9. [Privacidad y comprobación de actualizaciones](#9-privacidad-y-comprobación-de-actualizaciones)
10. [Versión portable](#10-versión-portable)
11. [Línea de comandos (spacewise-cli)](#11-línea-de-comandos-spacewise-cli)
12. [Instalación y firma](#12-instalación-y-firma)
13. [Seguridad](#13-seguridad)

## 1. Antes de empezar

- Spacewise es para **Windows 10 (versión 22H2 o posterior) y Windows 11, de 64 bits**.
- Necesita **WebView2** (el motor de páginas de Microsoft). Si no está instalado, la app lo dice y no abre
  ninguna ventana.
- No necesita permisos de administrador para el uso normal. Algunas zonas del sistema solo se pueden limpiar con
  administrador; en la versión actual se muestran como información y no se tocan.

## 2. Analizar el disco

Al escanear, Spacewise recorre:

- los **discos fijos** (C: primero, después el resto);
- las **unidades extraíbles y USB**, que se escanean y se muestran, pero no se limpian nunca (ver el apartado 3).

Las unidades de red y las unidades de CD o RAM no entran en el análisis.

El resultado muestra cada carpeta con su tamaño y una barra. Un archivo que tiene varios enlaces (hardlinks) se
cuenta una sola vez, así que el total no se infla. Por ejemplo, la caché de `uv` comparte archivos con los entornos
virtuales de Python y su tamaño aparente puede ser mucho mayor que el espacio que libera de verdad; la app lo
indica en la explicación de la regla.

## 3. Zonas protegidas y unidades extraíbles

**Zonas protegidas.** Algunas carpetas y archivos sensibles se miden y se muestran en los gráficos con su tamaño
y un **candado**. No ofrecen ninguna acción: ni limpieza, ni borrado, ni inclusión en una vista previa. Spacewise
no las toca aunque una regla las mencione.

**Unidades extraíbles y USB.** Se escanean y se muestran para que veas qué ocupan. En ellas todos los candidatos
son **solo informativos**: no hay botón de limpiar. Si conectas una memoria USB, Spacewise la lista junto a C: y D:,
pero no borra nada de ella.

## 4. Limpiar: la Papelera por defecto

Spacewise propone candidatos de la lista de reglas. Cada candidato muestra:

- el **tamaño** que se puede recuperar;
- una **explicación** de qué es y qué pasa si lo borras;
- un **nivel de riesgo**: `seguro`, `revisar` o `peligroso`.

Puedes marcar los candidatos que quieras. Por defecto, **todo va a la Papelera de Windows**. Esto significa que
puedes restaurarlo mientras la Papelera no esté vacía.

Ten en cuenta:

- Tras una limpieza, la app distingue **«movido a la Papelera»** de **«liberado»**. El espacio no se libera hasta que
  vacíes la Papelera.
- Vaciar la Papelera es un **paso aparte**, con su propia confirmación.
- Si Windows no puede enviar un elemento a la Papelera (por ejemplo, porque es más grande que la cuota de la
  Papelera de su unidad), ese elemento se marca como **no reciclado** y no se borra en silencio. Queda en su sitio.

## 5. Restaurar lo que se envió a la Papelera

Lo que se movió a la Papelera se puede restaurar desde la **Papelera de reciclaje de Windows**, como cualquier
archivo borrado. Spacewise guarda un **registro de operaciones** con la ruta original de cada elemento, para que
sepas dónde estaba. El registro está en tu carpeta de datos (ver el apartado 10) y se rota cuando pasa de 10 MB.

Si vaciaste la Papelera, el elemento ya no se puede restaurar desde ella. Por eso las reglas de borrado
definitivo tienen la doble confirmación del apartado siguiente.

## 6. Borrado definitivo

El borrado definitivo, sin pasar por la Papelera, **solo se ofrece** para candidatos que cumplen **todas** estas
condiciones:

- su regla es de borrado directo (`delete` o `recycle`), no un comando externo;
- su riesgo es `seguro`, y la herramienta o Windows la vuelven a crear sin pérdida (`regenerates`);
- no necesita administrador.

Son **catorce reglas** en la versión actual. La app las marca como tales. En cualquier otra regla, el borrado va
siempre a la Papelera.

El borrado definitivo tiene **dos confirmaciones**:

1. Un **primer diálogo** de la app lista qué se borrará para siempre y cuánto espacio ocupa. Nada aparece marcado
   por defecto.
2. Un **segundo diálogo, nativo de Windows**, pide una acción distinta del primer clic: marcar la casilla
   «Entiendo que no se puede deshacer» y pulsar **«Borrar definitivamente»**. El botón por defecto es **Cancelar**.

Sin la segunda confirmación, Spacewise no borra nada de forma definitiva.

## 7. Reglas de solo guía e informativas

Hay tres tipos de reglas que la app no ejecuta:

- **Reglas informativas**: las que requieren administrador y las de riesgo `peligroso`. Muestran tamaño y
  explicación, y la acción oficial como texto para copiar o como enlace a la página de Configuración de Windows
  que corresponde (`ms-settings:`). No tienen botón de ejecutar.
- **Reglas de solo guía** (`guide_only`): muestran el comando oficial para copiar con el botón «Copiar». La app no
  lo ejecuta; lo ejecutas tú, si quieres, en tu terminal.
- Los candidatos de unidades extraíbles, que son siempre informativos (apartado 3).

## 8. Herramientas oficiales (npm, pip, uv y otras)

Para algunas cachés, la limpieza oficial de la herramienta es mejor que borrar archivos a mano. Por ejemplo,
`uv cache prune` o `npm cache clean --force`. En esos casos Spacewise:

- ejecuta el programa de la herramienta con **argumentos fijos**, sin pasar por una shell ni por un fichero `.cmd`;
- busca la herramienta real. Si `pnpm` o `yarn` son **shims de corepack** (envoltorios de la herramienta que
  Node instala), Spacewise no lanza corepack; busca el paquete real en la caché de corepack.

**Verificación del ejecutable.** Antes de lanzar un programa externo, Spacewise comprueba su firma y su versión.
El resultado puede ser:

- **verificada**: la firma y la versión cuadran con la tabla de versiones conocidas;
- **no confiable**: la firma no es válida, el publicador no es el esperado o los ficheros no cuadran con la versión
  conocida. Spacewise **nunca lo ejecuta**;
- **versión desconocida**: el programa no está en la tabla de versiones conocidas. Es el caso normal de
  `cargo-cache` cuando lo instalaste con `cargo install`, porque se compila en tu equipo y no tiene firma oficial.
  Spacewise **pide tu confirmación** antes de usarlo, mostrando su ruta, su SHA-256 y el motivo. En modo
  desatendido (tareas programadas) se salta.

La frase **«revocación no comprobable»** significa que la firma parece válida, pero Spacewise no pudo consultar si
el certificado fue revocado (por ejemplo, sin conexión o en modo solo caché). En ese caso el resultado es **versión
desconocida**, nunca «verificada».

## 9. Privacidad y comprobación de actualizaciones

- **Sin telemetría.** Spacewise no envía analítica, informes de fallos, rutas ni identificadores del equipo o del
  usuario.
- **Una sola conexión de red**: la comprobación de actualizaciones contra las versiones publicadas en GitHub.
  Al arrancar, mira si hay una versión nueva. Si la hay, **te pregunta antes** de descargar o instalar nada. Nunca
  instala sin tu confirmación.
- **Puedes apagarla** en **Ajustes**. Con la comprobación apagada, la app no hace ninguna petición de red. Un fallo
  de red en la comprobación no muestra ningún error bloqueante.
- Los datos (ajustes, último escaneo, registro de operaciones y historial) se quedan en tu equipo.

## 10. Versión portable

La versión portable es un zip que no necesita instalación. Para usarla:

1. Descomprime el zip en una **carpeta propia y vacía**, por ejemplo `%USERPROFILE%\Apps\Spacewise`.
2. Abre `Spacewise.exe`. Para que los datos se guarden junto al programa, crea un **fichero** llamado `portable`
   (sin extensión) en la misma carpeta que el `.exe`. Si es una carpeta con ese nombre, no cuenta.
3. Con ese fichero, los datos van a la carpeta `data\` junto al `.exe`. Sin él, van a
   `%LOCALAPPDATA%\Spacewise\`, igual que en la versión instalada.

Diferencias con la versión instalada:

- **No registra tareas programadas.** No aparece la sección de programación y el CLI portable rechaza los comandos
  de tareas. Si necesitas limpiezas programadas, usa la versión instalada.
- **Las actualizaciones solo avisan.** Si hay una versión más nueva, la app muestra el número de versión y un botón
  que abre en tu navegador la página de versiones del repositorio. No descarga ni instala nada.
- **No añade carpetas a la búsqueda de DLL.** Puedes ponerla en cualquier sitio, incluso en Descargas, sin que el
  programa cargue DLL desde esa carpeta.
- **No deja rastro fuera de su carpeta y de `%LOCALAPPDATA%\Spacewise\`**: no escribe claves propias en el registro.

**Cómo actualizar la versión portable a mano.** Descarga el zip nuevo, descomprímelo en una carpeta nueva y vacía,
copia allí tu fichero `portable` y, si quieres conservar tus datos, la carpeta `data\`. Cuando compruebes que la
nueva funciona, borra la carpeta antigua.

## 11. Línea de comandos (spacewise-cli)

`spacewise-cli.exe` es la versión de consola del motor. Sirve para escanear, planificar y limpiar desde un script,
y para las tareas programadas de la versión instalada.

Es una aplicación de subsistema `windows`, así que desde `cmd.exe` o PowerShell **no espera ni imprime de forma
fiable**. Para usarla desde una consola, lánzala así:

```bat
start /wait spacewise-cli.exe <subcomando>
```

Subcomandos principales: `scan`, `plan`, `clean`, `bench`, `tasks` (solo en la versión instalada) y `wait-idle`.

- `bench` imprime su resultado en JSON al adjuntarse a la consola.
- `wait-idle` espera a que no haya otra limpieza en marcha. Devuelve un código de salida:
  - **0**: libre; no hubo que terminar nada.
  - **3**: el proceso que retenía la espera se terminó a la fuerza al vencer el plazo.
  - **4**: no se pudo liberar; el instalador aborta la actualización con un mensaje.

## 12. Instalación y firma

<!-- TODO(T35): instalación y firma -->

Los pasos de instalación, la explicación de la firma (modo de prueba y firma de producción) y la forma de
comprobar el instalador con `SHA256SUMS` se añadirán cuando se publique la primera versión.

## 13. Seguridad

- Spacewise no borra nada fuera de los candidatos que muestra, ni en zonas protegidas, ni en unidades extraíbles.
- Las limpiezas van a la Papelera salvo la excepción del apartado 6, que tiene dos confirmaciones.
- Si encuentras un problema de seguridad, repórtalo en privado, como explica [SECURITY.es.md](../SECURITY.es.md).
- El modelo de amenazas, con lo que protegemos y los riesgos que aceptamos, está en
  [docs/security/threat-model.md](security/threat-model.md).

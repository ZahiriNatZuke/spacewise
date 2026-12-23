# Spacewise

Spacewise es un analizador y limpiador de disco para Windows. Muestra qué ocupa el espacio de tu disco, encuentra
cachés y restos que se pueden recuperar sin riesgo y los limpia con confirmaciones claras. Es gratuito y de código
abierto, con licencia MIT.

> English version: [README.md](README.md)

![Resumen de Spacewise tras analizar el disco C: una barra reparte el espacio usado entre juegos, aplicaciones, sistema, otros y archivos personales, y debajo dice cuánto se puede recuperar y lo que ocupa la Papelera](docs/screenshot.es.png)

Hecho con Tauri 2, Rust y React.

## Qué hace

- **Analiza discos fijos, extraíbles y de red** y muestra en qué se va el espacio, con una barra por categorías y un
  mapa de carpetas. Un disco fijo tiene que ser NTFS para analizarlo.
- **Es cuidadoso fuera de los discos fijos.** Las unidades de red se analizan y nunca se limpian. En una unidad
  extraíble o USB solo limpia si es NTFS y tiene la Papelera activa: solo archivos, siempre a la Papelera y tras una
  confirmación aparte.
- **Busca espacio recuperable** con una lista de reglas, y separa lo que se vuelve a crear solo de lo que conviene mirar
  antes. Puedes ver los archivos de cada limpieza antes de confirmar.
- **Dice el espacio que de verdad se ganó**, medido en el disco, y lo que sigue ocupando la Papelera.
- **Envía lo que borra él mismo a la Papelera de reciclaje por defecto**, para que lo puedas restaurar. Lo que limpian
  las herramientas externas (npm, pnpm…) y las limpiezas de administrador no pasa por ella y no se puede recuperar; la
  app lo dice antes de que confirmes.
- **Ofrece el borrado definitivo solo en unas pocas limpiezas seguras**, tras dos confirmaciones (ver la guía).
- **Protege las carpetas sensibles**: las zonas protegidas se miden y se muestran con un candado, pero nunca
  ofrecen acciones.
- **No envía telemetría.** Solo se conecta para buscar actualizaciones, que puedes apagar, y para enviar un informe de
  error si lo permites.
- **Se explica sola.** Un recorrido guiado sobre datos de ejemplo enseña cada funcionalidad clic a clic, y la guía entera
  está dentro de la app, sin internet.
- **Habla español, inglés, portugués de Brasil, francés e italiano.**
- **Funciona sin permisos de administrador.** Los restos del propio Windows sí los necesitan: se limpian solo cuando
  lo pides, con un ayudante aparte y tras el aviso de Windows.
- **Se ofrece como instalador o como zip portable** que guarda sus datos junto al programa.

## Cómo se ve

![Explorar: el disco como un mosaico de carpetas coloreadas por categoría, con un panel al lado que detalla la carpeta elegida](docs/screenshot-explore.es.png)

![Limpieza: las limpiezas en grupos, con lo que pasa si se hace cada una y su tamaño](docs/screenshot-cleanup.es.png)

![Historial: un gráfico con todas las limpiezas y, en la que está abierta, una barra por cada cosa limpiada](docs/screenshot-history.es.png)

Las capturas usan datos de ejemplo.

## Documentación

- Guía de usuario: [Español](docs/guide.es.md), [English](docs/guide.en.md), [Português](docs/guide.pt.md),
  [Français](docs/guide.fr.md), [Italiano](docs/guide.it.md). También está dentro de la app: botón `?` o F1
- [Política de seguridad](SECURITY.es.md) y [cómo informar de una vulnerabilidad](SECURITY.es.md#cómo-informar-de-una-vulnerabilidad)
- [Privacidad](docs/privacy.es.md) (qué datos se guardan y qué sale del equipo)
- [Firma y comprobación de descargas](docs/signing.es.md)
- [Modelo de amenazas](docs/security/threat-model.md)
- [Formato de las reglas](docs/rules/README.md)

## Descarga

Descarga la última versión desde la [página de Releases](https://github.com/ZahiriNatZuke/spacewise/releases/latest).

- **Instalador** (`Spacewise_<versión>_x64-setup.exe`): instala la app por usuario, en la carpeta fija
  `%LOCALAPPDATA%\Programs\Spacewise`, sin permisos de administrador. No hay página para elegir otra carpeta. Se
  mantiene al día (tú confirmas cada actualización) y puede programar limpiezas.
- **Portable** (`Spacewise-<versión>-portable-x64.zip`): descomprímelo en una carpeta propia y vacía y abre
  `Spacewise.exe`. Para guardar todos sus datos junto al programa, crea un fichero vacío llamado `portable` (sin
  extensión) junto a `Spacewise.exe` antes de abrirlo. Con el fichero `portable` y en una unidad fija puede programar tareas con su propio CLI, y puede descargar y aplicar una actualización firmada cuando lo confirmas. La portable funciona desde cualquier carpeta.

**Comprueba la descarga.** Cada release trae un fichero `SHA256SUMS`. En PowerShell, calcula el hash y compáralo con
la línea que corresponde:

```powershell
Get-FileHash -Algorithm SHA256 .\Spacewise_<versión>_x64-setup.exe
```

Si no coinciden, no ejecutes el fichero. Hay más detalles en [la guía de firma](docs/signing.es.md).

**Windows SmartScreen.** El instalador aún no lleva firma Authenticode, así que Windows puede mostrar un aviso al
ejecutarlo (el zip portable va sin firma igual). Para ejecutarlo de todos modos, tras comprobar el SHA-256 de arriba,
pulsa «Más información» y después «Ejecutar de todas formas»; con el zip, descomprímelo y abre `Spacewise.exe` del mismo
modo. La guía de firma explica por qué y cómo verificar el fichero.

**Requisitos:** Windows 10 22H2 o Windows 11, de 64 bits (x64). Los cambios de cada versión están en el
[registro de cambios](CHANGELOG.md).

## Estado

Spacewise está en la versión 0.9.0. La [guía de usuario](docs/guide.es.md) describe la
app tal como es hoy.

## Contribuir y seguridad

Si encuentras un problema de seguridad, repórtalo en privado, como se explica en [SECURITY.es.md](SECURITY.es.md).
Por favor, no abras un issue público para eso.

## Licencia

MIT. Ver [LICENSE](LICENSE).

# Spacewise

Spacewise es un analizador y limpiador de disco para Windows. Muestra qué ocupa el espacio de tu disco, encuentra
cachés y restos que se pueden recuperar sin riesgo y los limpia con confirmaciones claras. Es gratuito y de código
abierto, con licencia MIT.

> English version: [README.md](README.md)

Hecho con Tauri 2, Rust y React.

## Qué hace

- **Analiza los discos fijos** (C: primero) y muestra dónde se va el espacio, con una barra de tamaño por carpeta.
- **Muestra las unidades extraíbles y las USB** para que veas qué contienen. Spacewise nunca limpia en ellas.
- **Busca espacio recuperable** con una lista de reglas. Cada candidato tiene tamaño, explicación y nivel de riesgo.
- **Envía lo que borra a la Papelera de reciclaje por defecto**, para que lo puedas restaurar.
- **Borra de forma definitiva solo en unos pocos casos**, y solo tras dos confirmaciones (ver la guía).
- **Protege las carpetas sensibles**: las zonas protegidas se miden y se muestran con un candado, pero nunca
  ofrecen acciones.
- **No envía telemetría.** La única petición de red es la comprobación de actualizaciones, que puedes apagar.
- **Funciona sin permisos de administrador.** Algunas zonas del sistema necesitan administrador; se muestran como
  información.
- **Se ofrece como instalador o como zip portable** que guarda sus datos junto al programa.

## Documentación

- [Guía de usuario (español)](docs/guide.es.md)
- [Política de seguridad](SECURITY.es.md) y [cómo informar de una vulnerabilidad](SECURITY.es.md#cómo-informar-de-una-vulnerabilidad)
- [Privacidad](docs/privacy.es.md) (qué datos se guardan y qué sale del equipo)
- [Firma y comprobación de descargas](docs/signing.es.md)
- [Modelo de amenazas](docs/security/threat-model.md)
- [Formato de las reglas](docs/rules/README.md)

## Instalación

El instalador instala la app por usuario, en la carpeta fija `%LOCALAPPDATA%\Programs\Spacewise`, sin permisos de
administrador. No hay página para elegir otra carpeta.

<!-- TODO(T36): los pasos de instalación en detalle, el zip portable y la comprobación de la firma se completan con la primera release (T35) -->

El zip portable y los pasos de la primera release se añadirán cuando se publique la primera versión. Cómo comprobar la
descarga está en [la guía de firma](docs/signing.es.md).

## Estado

Spacewise está en desarrollo. La primera versión pública es parte del MVP. La interfaz todavía no es definitiva,
así que la guía describe el comportamiento según la especificación.

## Contribuir y seguridad

Si encuentras un problema de seguridad, repórtalo en privado, como se explica en [SECURITY.es.md](SECURITY.es.md).
Por favor, no abras un issue público para eso.

## Licencia

MIT. Ver [LICENSE](LICENSE).

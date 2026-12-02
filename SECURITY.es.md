# Política de seguridad

> English version: [SECURITY.md](SECURITY.md). Las dos versiones dicen lo mismo; si no coinciden, manda esta.

## Cómo informar de una vulnerabilidad

Por favor, **no abras un issue público** para un problema de seguridad.

Infórmalo en privado por **GitHub Security Advisories** en este repositorio: abre la pestaña **Security** y elige
**Report a vulnerability** (Informar de una vulnerabilidad). Se abre un hilo privado con los mantenedores, donde
podemos hablar del problema, preparar la corrección y coordinar la publicación.

Incluye, si puedes:

- la versión de Spacewise (o el commit) y la versión de Windows;
- los pasos para reproducirlo, con la entrada más pequeña que lo provoca;
- qué esperabas y qué pasó;
- el impacto que crees que tiene (por ejemplo, borrar archivos fuera del alcance permitido, ejecutar un programa
  inesperado o enviar datos por la red).

No incluyas datos personales reales, tokens ni rutas privadas. Usa marcadores como `%USERPROFILE%`.

## Plazos de respuesta

Son los plazos que nos proponemos. No son una garantía, porque el proyecto se mantiene con voluntarios, pero si
no podemos cumplirlos te lo diremos.

| Paso                                                                        | Plazo                                                                                                            |
| --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Confirmación de que recibimos el informe                                    | 7 días                                                                                                           |
| Primera valoración (confirmado, no confirmado o hace falta más información) | 14 días                                                                                                          |
| Corrección o plan de mitigación de un problema confirmado                   | 30 días si la gravedad es alta o crítica                                                                         |
| Publicación del problema                                                    | Acordada contigo; por defecto, 90 días después del informe o cuando se publique la corrección, lo que pase antes |

## Versiones con soporte

Solo la **última versión publicada** recibe correcciones de seguridad. Las versiones anteriores no se parchean:
actualiza a la última.

Hasta que se publique la primera versión no hay versiones con soporte y el código está en desarrollo.

## Alcance

Dentro del alcance:

- la aplicación Spacewise (interfaz, motor y la herramienta de línea de comandos `spacewise-cli`);
- el instalador, el zip portable y la comprobación de actualizaciones;
- el código de este repositorio y sus flujos de compilación y publicación.

Fuera del alcance:

- las herramientas que Spacewise ejecuta (npm, pnpm, yarn, pip, uv, NuGet, Cargo y otras) y sus propios fallos,
  salvo que Spacewise las haga correr de forma insegura;
- problemas que requieren un atacante que ya controla la cuenta del usuario, salvo que Spacewise lo empeore;
- denegaciones de servicio que solo afectan a tu propia sesión;
- la falta de certificado de firma o los avisos de SmartScreen en versiones publicadas antes de configurar el
  certificado de firma de producción (las notas de la versión lo indican).

El modelo de amenazas está en [docs/security/threat-model.md](docs/security/threat-model.md). Lista lo que ya
protegemos y los riesgos que aceptamos.

## Protección para quien investiga

Si actúas de buena fe, sigues esta política y evitas violar la privacidad, destruir datos o interrumpir el
servicio, no emprenderemos acciones legales contra tu investigación.

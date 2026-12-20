# Brief: Close the findings of the 0.5.3 audit (security, robustness, usability)

## Problem

La revisión de la 0.5.3 (2026-12-19) dejó hallazgos de seguridad en la distribución, de robustez, de pruebas y de primer
uso. Ninguno es crítico, pero todos son anteriores a poder llamar a la app 1.0, se venda o no.

## Desired outcome

Todos los hallazgos de la revisión cerrados en el código, con su prueba, sin cambiar lo que la app ya hace bien. El
número de versión (0.6 o 1.0) lo decide el dueño al final; este cambio no lo toca.

## In scope

- Seguridad de la distribución: firma del actualizador aislada, elevación solo desde carpetas cerradas, ayudante en la
  actualización portable, confirmación nativa al programar limpiezas, marcadores solo por el selector nativo.
- Robustez: guardado durable de ajustes, disco lleno, unidad que desaparece, handles tras escanear, ficheros truncados.
- Pruebas y CI: auditoría semanal de dependencias y recorrido automático sobre la app real.
- Primer uso: bienvenida, ayuda dentro de la app, tamaño mínimo de ventana, textos confusos, plurales.
- Documentos al día.

## Out of scope

- Firma Authenticode de producción (hace falta un certificado; decisión de pago pendiente).
- Todo lo de la Microsoft Store: empaquetado MSIX, licencia, prueba, cambio de nombre.
- Idiomas nuevos; partir ficheros grandes; virtualizar listas.
- Pruebas manuales en Windows 10, con lector de pantalla y en equipos modestos: las hace el dueño.

## Constraints and risks

- La UI nueva (bienvenida y ayuda) necesita maqueta aprobada por el dueño antes de implementarse.
- Sin dependencias nuevas. Sin tocar la versión ni publicar.
- El formato de ajustes cambia (campo nuevo): tiene que abrir los ficheros de versiones anteriores.

## Open questions

- Dirección del canal de soporte propio (correo o página) para «Acerca de». Hasta tenerla, queda fuera.
- Ajustes de GitHub que solo decide el dueño: alertas de Dependabot y *environment* con aprobación para la firma.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-19 Original request, verbatim:

  > Mira, independientemente de esta investigación que estamos haciendo ahora mismo para el tema de ver si se publica la aplicación en el tienda de Microsoft y todo eso, quiero que paralelamente vayas trabajando en la implementación de todos los ajustes que detectaste que necesita la revisión de rendimiento, seguridad, usabilidad, etc. Independientemente si se publica o no, de pago o no, lo que sea, eso hay que cerrarlo y ya veremos si eso sale como 1.0 o subimos a la 0.6. Pero bueno, todo eso que tú detectaste, vamos a implementarlo de una.
- L2 2026-12-19 Spec y plan escritos y revisados por un juez independiente (2 bloqueantes corregidos en el plan).
  Desliz: T4, T11 y parte de T5 se implementaron mientras corría la revisión del plan, antes del gate; sus pruebas
  pasan y el plan las recoge. Quedan T1-T3, T5 (usuario anterior sin fichero), T6-T10, T12-T17.
- 2026-12-19 (noche): hechas todas las tareas menos tres. Quedan: la pantalla de bienvenida y la ayuda (T15), que esperan que el dueño apruebe `design/mockups/v06/`; las capturas de `docs/` (T16), que van después; y el cierre de los registros viejos (T17), que quedó en `verifying` porque aprobar con excepción lo decide el dueño. Sin commit. Falta correr build y supply-chain, la revisión por niveles y la de seguridad. Los flujos nuevos de GitHub (publicación, semanal, recorrido) no se han probado: hace falta un push.
- 2026-12-19 (cierre de sesión): revisión de seguridad independiente: aprobable, tres puntos menores (regla del job de firma ampliada; quedan la clave en un entorno protegido de GitHub, que es del dueño, y abrir el ayudante con un handle sin compartir para cerrar la carrera entre juzgar y lanzar). Revisión de cumplimiento: aprobable con notas; corregido el motivo en Limpieza, la regla de cargo y el nivel de `pnpm audit`. Recorrido sobre la app compilada puesto al día y en verde. Sigue sin commit y en `implementing`.
- 2026-12-19 (tras la respuesta del dueño): aprueba la bienvenida y rechaza la maqueta de la ayuda; aprueba cerrar los registros de la 0.3 y la 0.4 y pide commit y push de lo cerrado. Bienvenida programada con sus pruebas. Queda: propuesta nueva de ayuda (REQ-014), capturas de `docs/`, y las revisiones finales del cambio.
- 2026-12-20: el dueño pide completar y subir todo lo pendiente salvo la ayuda. Hecho: el ayudante queda retenido (abierto sin compartir escritura ni borrado) entre juzgarlo y lanzarlo, con pruebas; capturas de `docs/` regeneradas. Segunda propuesta de ayuda sobre las pantallas reales (`design/mockups/v06/ayuda-v2-*.png`): fila «Guía de uso» en el grupo de ayuda de «Acerca de» y enlace «Saber más» junto a la frase del desfase con Windows; espera su respuesta. El cambio sigue abierto por REQ-014. Sin probar con UAC real: el lanzamiento elevado con el ayudante retenido (solo lo puede aceptar el dueño); sí probado que un programa retenido arranca sin elevar.
- 2026-12-20 (publicación): el dueño aprueba la ayuda y pide publicar sin dejar nada pendiente; se elige la versión 0.6.0. Hecho además: ayuda programada, notas de los dos jueces corregidas, plurales de las ventanas nativas y del aviso de la tarea, política de contenido sin estilos en línea (probada en la app compilada), capturas de todas las pantallas en claro y oscuro en `design/screens/current/`. Se deja como está, con motivo: partir ficheros grandes (la auditoría pide hacerlo tras la 1.0), virtualizar listas (la auditoría lo condiciona a medir lentitud, que no se ha visto), canal de soporte propio (falta la dirección, que es del dueño), prueba con Narrador y en Windows 10 (manuales).
- 2026-12-20 (cierre): 0.6.0 publicada desde `main` (PR #32, etiqueta `v0.6.0`); el flujo de publicación nuevo pasó a la primera. Comprobado lo publicado: sumas, firmas, rechazo de un zip alterado, recorrido de 11 pasos sobre la portable descargada y actualización real de la 0.5.3 a la 0.6.0. Queda del dueño: probar una vez «Analizar como administrador» y, si quiere, mover la clave de firma a un entorno protegido.

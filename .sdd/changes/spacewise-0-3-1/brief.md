# Brief: Spacewise 0.3.1: limpiezas bloqueadas, motivos y memoria de lo limpiado

## Problem

En la PC del usuario, todas las limpiezas que lanzan una herramienta (npm, pnpm, yarn, uv, pip, dotnet) acaban en
`command_not_run:blocked` desde la 0.1.0: un `.yarnrc` en la carpeta de usuario, que Yarn 1 crea solo con la fecha de
su última comprobación, bloquea cualquier herramienta. La revisión dice «Herramienta verificada» y el resultado solo
dice «Otro resultado». Además, la app olvida lo limpiado al cambiar de disco o al cargar un escaneo guardado, abrir un
escaneo guardado no muestra que está cargando, y los `.venv` y `node_modules` de proyectos salen como «Seguro».

## Desired outcome

Lo que se marca se limpia o se dice por qué no, antes y después; lo limpiado no vuelve a ofrecerse hasta reanalizar.

## In scope

- Bloqueo por configuración, aviso en la revisión, motivos en el resultado, memoria de lo limpiado por disco,
  indicador de carga, riesgo de las carpetas de proyectos, release 0.3.1.

## Out of scope

- Rediseño del flujo de limpieza, botones deshabilitados y confirmación única: van en la 0.4 (aprobado por el usuario).

## Constraints and risks

- La comprobación de carpetas superiores es una defensa (F5-15 a F5-17 del modelo de amenazas): se acota, no se quita.
- Ningún cambio puede hacer que se borre algo que la vista previa no mostró.

## Open questions

- Ninguna.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-13 Original request, verbatim:

  > Sacar la 0.3.1 con los fixes: arreglar el bloqueo por .yarnrc sin perder la protección, avisar de los bloqueos antes de limpiar y dar siempre el motivo, recordar lo limpiado por disco, añadir el indicador de carga y sacar los proyectos de «Seguro». Después, la 0.4 con la revisión de UX.
- 2026-12-13: durante la revisión el usuario añade: «pero entonces esa mierda no aporta ninguna informacion, para que
  carajo esta entonces?» (la unidad de Google Drive, REQ-010) y «es que todos los bordes o elementos similares son
  excesivamente gruesos, eso no tiene ningun puto sentido» (gráficos de Explorar, REQ-011).

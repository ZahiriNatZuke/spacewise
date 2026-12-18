# Brief: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Problem

NuGet no limpia, hay detalles de interfaz que una persona que prueba la app ha señalado, y no existe forma de
informar de un error desde la propia app.

## Desired outcome

La 0.5.0 publicada con los fallos corregidos, los cambios de interfaz aprobados en maqueta y los reportes a GitHub.

## In scope

### Fallos

1. **NuGet no limpia nada.** `dotnet nuget locals all --clear` acaba con código 1 y 0 bytes liberados.
   Causa reproducida: `crates/cleaner/src/child_env.rs` no pasa `ProgramFiles` y NuGet responde
   `Value cannot be null. (Parameter 'path1')`. Con `ProgramFiles` (o `ProgramFiles(x86)`) sale con 0 y borra;
   con `ProgramData` sola, no. Arreglo: darla solo a `dotnet`, con la ruta que da Windows y no la heredada.
   Prueba: `dotnet` real con las cuatro cachés desviadas (`NUGET_PACKAGES`, `NUGET_HTTP_CACHE_PATH`,
   `NUGET_SCRATCH`, `NUGET_PLUGINS_CACHE_PATH`) a una carpeta temporal.
2. **«Ver más como administrador» sigue tras analizar como administrador.** `SummaryScreen.tsx` solo mira si el
   disco lo admite; la interfaz no sabe cómo se hizo el análisis. Hay que guardarlo y enviarlo, también para
   análisis guardados y para cuando el elevado cae al normal.
3. **Texto un píxel alto en los botones de Ajustes** (Sistema / Claro / Oscuro). Componente `Segmented`; medir
   también el resto de botones y a varias escalas de Windows.

### Cambios por pantalla

4. **Barra lateral:** entrada «Duplicados» antes de «Historial» y quitar la marca amarilla de la izquierda; el
   elemento activo queda con su fondo. Sin análisis, la pantalla ofrece analizar.
5. **Duplicados:** cada grupo plegado con el nombre del archivo; al abrir, las copias con casilla, ruta y fecha, y
   un pie con lo que se puede liberar.
6. **Limpieza en curso:** contador de tiempo total además del paso, y destello de la barra de progreso adaptado a
   cuando ya hay un tramo completado.
7. **Animación de carga:** el amarillo rota al azar entre las tres barras al cambiar de largo.
8. **Historial:** lo que creció en rojo y lo que bajó en verde, siempre con su signo; más aire en la columna activa
   del gráfico.
9. **Color de acento:** opción en Ajustes (Spacewise o el de Windows) para enlaces y selección, con contraste
   comprobado en claro y oscuro.

### A probar en maqueta antes de decidir

10. Rutas en una etiqueta tenue con icono de carpeta y tamaños en etiqueta de color, solo donde no sobrecargue.

### Visto en la captura, no pedido

11. Durante el paso 2 la terminal sigue enseñando la salida de uv del paso 1.
12. uv dice 107,6 GiB y la app 10,5 GB (tamaño lógico frente a espacio ganado en el disco): falta explicarlo.

### Dudas

- El final del audio 2 no se entiende bien: parece pedir cuánto se libera por archivo, además del total del grupo.
- «Sin amarillo salvo en la acción principal» es contrato de diseño: el punto 9 lo tiene que respetar.

### Acerca de y reportes

13. **Acerca de:** versión, repositorio, desarrollador y licencia.
14. **Reportar desde la app:** error, idea o sugerencia; abre GitHub con el formulario ya relleno.
15. **Error fatal:** informe sin datos personales, con lo mínimo del equipo para reproducirlo, enviado a un servicio
    intermedio (Cloudflare Worker) que guarda el token, limita abusos, agrupa repetidos y crea el issue.
16. **Privacidad en Ajustes:** en el primer error fatal se enseña el informe exacto y se pregunta siempre, solo esta
    vez o nunca; se cambia en Ajustes.

## Out of scope

- Telemetría o estadísticas de uso. Enviar rutas, nombres de archivos o el registro completo.

## Constraints and risks

- Ningún token dentro de la app: se podría extraer. El token de GitHub del Worker, solo issues de este repo.
- Los issues son públicos. El saneador de `crates/diaglog` quita usuario y equipo, pero deja el resto de las rutas:
  el informe necesita una lista cerrada de campos y quitar las rutas enteras.
- `src/i18n` (`offline`), README, `docs/privacy.*`, `SECURITY.*` y el modelo de amenazas prometen una sola conexión y
  ningún informe de fallos: cambian en la misma versión.
- Ajustes guardados: formato 5 a 6, con migración.
- Amarillo reservado a la acción principal; el acento por defecto es el de Spacewise.

## Open questions

- Ninguna que bloquee. Etiquetas de rutas y tamaños: se deciden en maqueta.

## Log

<!-- L1 is the original request, verbatim. Redact secrets and personal data (for example an e-mail
address becomes <email redacted>) before recording. Add one short entry per session: where the work
stopped and what remains. -->

- L1 2026-12-18 Original request, verbatim:

  > Y ya que estamos, la aplicación debería tener una opción para la clásica de About, para saber, repo, versión, desarrollador, la versión, si quieres ahí mismo, o como mejor lo entiendas, de, como reporte de features, sugerencias, errores, que caigan directamente en GitHub, que es la mejor opción que tenemos ahora mismo, y la de internamente cuando la aplicación tenga un error, un error fatal, de esto que se genera en un log importante, que automáticamente eso genere un issue o lo que sea en GitHub con toda la información, sin información personal de la persona ni de la PC, o de la PC lo mínimo necesario para poder replicar el error en caso que sea necesario, si no, simplemente el log del error de la aplicación. Y esa opción se debe poder ajustar desde los settings en el tema de privacidad. Ojo ahí. De decir, la persona no quiere que cuando hay un error se envíe esa información automáticamente al repo en GitHub. Sí, me cuadra. Esto es aparte, ¿no? Del último mensaje que mandaste, me cuadra todo eso para la 05. Así que el objetivo de esta sesión es implementar todo esto, hacer todas las correcciones correctas. Si por el camino, en las revisiones, qué sé yo, aparece algún otro fallo, tanto de interfaz como de código, se soluciona. Y luego que se tenga todo, entonces, pues publicamos la versión nueva.
- L2 2026-12-17 El dueño aprobó el alcance de los puntos 1 a 12, el servicio intermedio en Cloudflare y preguntar la
  primera vez, y autorizó publicar la versión cuando todo esté corregido.
- L3 2026-12-17 Parada para autorizar el MCP de Cloudflare y reiniciar la sesión. Nada de código escrito. Sigue:
  arreglar NuGet (`ChildEnv::build`, solo para `dotnet`: `ProgramFiles` y `ProgramFiles(x86)` desde
  `SHGetKnownFolderPath`, nunca heredadas; prueba en `crates/cleaner/tests/child_env.rs`), después `research.md`,
  `spec.md`, `plan.md` y las maquetas.
- L4 2026-12-18 NuGet arreglado (T1). MCP de Cloudflare autorizado. El dueño aprobó las maquetas con cambios, ya en la spec:
  gráficos de Historial rehechos, textos con aire, sin iconos de relleno, todos los botones alineados, aviso de error sobre
  fondo difuminado y sin datos técnicos a la vista, barra de progreso con un solo efecto y cabecera de la limpieza fija.
  Historial: etiqueta en la cifra y ruta como enlace.
- 2026-12-18 — **Objetivo y permisos del dueño (no volver a preguntar).** Meta: todo el feedback, más cualquier fallo de código,
  interfaz o seguridad que aparezca, resuelto antes de abrir el PR. Permiso dado desde ya para: subir los cambios, abrir el PR,
  corregir lo que falle en el CI y sacar la versión nueva. Orden: 1) todo resuelto; 2) PR; 3) CI entero en verde; 4) publicar la
  0.5.0 y comprobar que la release está lista en GitHub; 5) subir el cierre del SDD; 6) memoria de sesión (se puede ir guardando lo
  importante por el camino); 7) resumen final y repaso de si quedó algo suelto. Solo entonces se da por terminada la sesión.
- 2026-12-18 — Hecho: NuGet, dato «analizado como administrador», botones centrados, maquetas. En marcha: servicio de informes
  (`services/reports`, agente aparte) y la pantalla de Duplicados.
- 2026-12-18 — **Añadido por el dueño:** «deberíamos poner que la aplicación tenga como opción visual este tipo de diseño que tienen las
  aplicaciones que son nativas de Windows, que tiene como un diseño acrílico […] una variante visual, tipo un tema, pero porque se
  habilita en los settings», cuidando en qué partes va, transparencia y difuminado. Y «tomar ideas de ahí [diseños conceptuales:
  menús, ajustes] para adaptar a la aplicación y darle un aire más fresco, más vivo, más moderno […] un último punch a nivel visual,
  usable, de workflow, de sensaciones». Dos investigaciones lanzadas; con sus informes se amplían spec y plan.
- 2026-12-18 — Decisiones: «Acerca de» muestra el usuario de GitHub y no el nombre completo (el repo lo prohíbe). La dirección del
  servicio entra al compilar (`SPACEWISE_REPORTS_URL`, variable del repo en GitHub): sin ella la función no existe. Microsoft pide
  mica para ventanas fijas y acrílico para lo pasajero; se ofrecen los dos porque el dueño pidió acrílico. El contenido, opaco.

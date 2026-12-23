# Hallazgos: funcionamiento y rendimiento de la interfaz

Revisado: estado y cliente IPC, `app/`, y la lógica de resumen, explorador, limpieza, duplicados, nube, historial, programación, ajustes, experto, actualización, fallo, ayuda, recorrido y acerca de. No revisado: `ipc/mock.ts`, `ipc/hostile.ts`, `ipc/types.ts` (grandes; son de desarrollo, recorrido o contrato, y ya hay pruebas de contrato con el motor), `explorer/labels.ts` y `text.ts`, `tour/script.ts`; no se ejecutó la app ni ninguna prueba.

## Hallazgos

### UILOGIC-1 · Media · funcionamiento
**Una preparación de plan pendiente no se anula al empezar la limpieza ni al cerrar el resultado**
- Dónde: `src/features/cleanup/useCleanup.ts:100-117` (`start` no toca `turn`), `:145-164`, `:166-192` (`approve`), `:265-267` (`retry`, `dismiss`); `src/app/state.tsx:522-534` (`plan-ready` pone `run: null`); `src/features/cleanup/ReviewScreen.tsx:550-555,644-651`; `ResultsPanel.tsx:257-275`.
- Qué pasa: `turn` solo cambia con `prepare`, `approve` y `close`. Lo que llega tarde sigue valiendo aunque la persona ya haya hecho otra cosa.
- Escenario A: en «Confirmar» se pulsa «Permitir <herramienta>» (no hay estado de espera mientras se arma su vista previa) y enseguida «Limpiar». La limpieza arranca; luego `approve` resuelve (aceptado o cancelado) y despacha `plan-ready`, que pone `run: null`: la pantalla de progreso desaparece, se pierden los eventos de avance y «Detener», con la limpieza corriendo.
- Escenario B: en el resultado se pulsa «Reintentar» y, mientras prepara, «Volver» (sigue activo). Al terminar la preparación, `then === 'run'` llama a `start` y la limpieza arranca sola en segundo plano (en disco fijo y sin borrado definitivo no hay diálogo nativo, `src-tauri/src/ipc/clean.rs:918-940`).
- Arreglo propuesto: `turn.current += 1` en `start` y `dismiss`; en `ReviewScreen`, deshabilitar «Limpiar» y «Permitir» mientras hay una aprobación en curso. Prueba: `buildPreview` diferido, pulsar «Permitir» y «Limpiar», resolver y comprobar que sigue la pantalla de progreso; igual con «Reintentar» + «Volver» (`runCleanup` no se llama).
- Confianza: alta en la lógica (no encontré prueba que lo cubra); la ventana dura lo que tarde `build_preview`.

### UILOGIC-2 · Media · funcionamiento
**Editar una tarea programada la cambia en silencio al disco que esté seleccionado**
- Dónde: `src/features/schedule/SchedulePanel.tsx:283` (`drive ?? tasks.find(...)`), `:514-518` (el disco solo se muestra en tareas nuevas); `src-tauri/src/scheduled_ipc.rs:765` guarda el disco recibido.
- Qué pasa: `drive` es el disco elegido en el lateral y tiene prioridad sobre el de la tarea.
- Escenario: hay una tarea para `D:`; con `C:` seleccionado se abre Programar, «Editar», se cambia la hora y se guarda. La tarea pasa a `C:`. En «Solo analizar» no hay ningún aviso; en «Limpiar» se aprueban además las reglas del análisis de `C:` (el diálogo nativo sí nombra el disco).
- Arreglo propuesto: al editar usar siempre `task.target.charAt(0)`, mostrar el disco en el formulario y, en modo «Limpiar», exigir el análisis de ese disco. Prueba: editar una tarea de `D:` con `drive="C"` y comprobar que `updateScheduled` recibe `D`.
- Confianza: alta.

### UILOGIC-3 · Media · funcionamiento
**Tras aceptar una actualización la app no muestra nada mientras descarga, y el instalador la cierra aunque haya una limpieza en curso**
- Dónde: `src/features/update/UpdateDialog.tsx:44-71` (`confirming` dura hasta que acaba `installUpdate`); `src-tauri/src/updater_ipc.rs:184-203,276` (confirmar, descargar e instalar en la misma llamada, sin mirar `cleanup_run`).
- Qué pasa: el diálogo se oculta para el aviso nativo y no vuelve hasta el final; los textos «Instalando…» y «Preparando…» nunca se ven.
- Escenario: se pulsa «Instalar» y se acepta; con conexión lenta la app parece normal varios minutos, la persona lanza una limpieza y al terminar la descarga el instalador cierra la app a mitad.
- Arreglo propuesto: separar la confirmación de la descarga (o emitir un evento al confirmar) para mostrar un estado «Descargando…», y que el motor rechace `run_cleanup` mientras instala y no instale con una limpieza en curso. Prueba: con `installUpdate` pendiente tras la confirmación se ve el aviso; prueba Rust de instalar con limpieza en curso.
- Confianza: alta en lo que se ve; media en el cierre a mitad (depende de que el plugin de actualización termine el proceso, como hace en Windows).

### UILOGIC-4 · Baja · funcionamiento
**Programar solo ve las 200 limpiezas más grandes del análisis**
- Dónde: `src/features/schedule/SchedulePanel.tsx:56,92-96`; `src-tauri/src/ipc/read.rs:543-576` (orden de mayor a menor).
- Qué pasa: las demás pantallas piden todas las páginas (`useRecommendations`); Programar pide una sola de 200 y filtra después por `seguro` y ejecutable.
- Escenario: un disco con más de 200 candidatos (muchas carpetas de proyectos, que son «Revisar» y grandes): reglas seguras pequeñas no se ofrecen, y de una regla con varias carpetas solo se aprueban las que entraron en la primera página.
- Arreglo propuesto: reutilizar `readAll` de `useRecommendations`. Prueba: simulador con 201 candidatos y la regla segura en el último.
- Confianza: alta.

### UILOGIC-5 · Baja · funcionamiento
**El análisis en memoria se asocia a la letra, no al disco: otro USB con la misma letra muestra el mapa del anterior**
- Dónde: `src/app/state.tsx:281-296` (`drives-loaded` no depura `results`, `analyzed` ni `readOnly` de letras que desaparecen o cambian), `:262-280`.
- Qué pasa: al releer discos se conserva todo lo apuntado por letra.
- Escenario: se analiza un USB en `E:`, se saca, se conecta otro que recibe `E:` y se vuelve a la ventana: Resumen y Explorar enseñan carpetas y cifras del primero como si fueran del segundo.
- Arreglo propuesto: en `drives-loaded`, soltar `results`/`analyzed`/`readOnly` de las letras ausentes o cuya capacidad o etiqueta cambió (mejor, que `DriveDto` traiga un identificador de volumen). Prueba del reductor.
- Confianza: media (no vi en el motor nada que suelte el árbol al desmontar; falta probarlo con dos USB).

### UILOGIC-6 · Baja · funcionamiento
**«Borrar datos locales» deja en pantalla las herramientas que acaba de retirar**
- Dónde: `src/features/settings/SettingsScreen.tsx:126-152,307`; `ApprovedToolsSection.tsx:35-48` (no depende de `savedEpoch`); `src-tauri/src/ipc/app.rs:271-290`.
- Qué pasa: tras borrar se releen ajustes y tamaños, pero no la lista de herramientas permitidas.
- Escenario: con una herramienta permitida se pulsa «Borrar datos locales»: la lista sigue mostrándola como permitida hasta salir de Ajustes; «Retirar» actúa sobre algo que ya no existe.
- Arreglo propuesto: pasar `epoch={savedEpoch}` a `ApprovedToolsSection` y ponerlo en las dependencias. Prueba: borrar datos y comprobar que la lista queda vacía.
- Confianza: alta.

### UILOGIC-7 · Baja · funcionamiento
**El botón «más» de la lista de archivos puede mezclar dos carpetas**
- Dónde: `src/features/cleanup/FileListDialog.tsx:74-82,162-166`.
- Qué pasa: al cambiar de carpeta o de búsqueda, el resultado anterior y su botón «más» siguen hasta que llega la página nueva.
- Escenario: en una carpeta grande se cambia el filtro y se pulsa «más» antes de la respuesta: se pide la consulta nueva con el desplazamiento de la vieja y se añade a los archivos anteriores.
- Arreglo propuesto: mostrar y usar `found` solo si `found.key === key`. Prueba: primera página diferida y comprobar que no hay botón «más».
- Confianza: alta en la lógica; ventana corta.

### UILOGIC-8 · Baja · rendimiento
**Un grupo de duplicados con miles de copias se calcula en tiempo cuadrático, aunque esté plegado**
- Dónde: `src/features/duplicates/DuplicatesScreen.tsx:141-196` (las copias se pintan dentro de `<details>` cerrado), `duplicates-model.ts:28-45` (`canPick` recorre todo el grupo por cada copia); `crates/cleaner/src/dupes.rs:48` limita grupos (2000), no copias por grupo.
- Qué pasa: cada repintado (marcar una casilla, «Mostrar más») cuesta n² por grupo y crea n filas en el DOM.
- Escenario: umbral 64 KiB sobre carpetas de desarrollo con un grupo de 5.000 copias iguales: unos 25 millones de iteraciones y 5.000 filas en cada clic.
- Arreglo propuesto: pintar las copias solo con el grupo abierto y contar una vez por grupo cuántas quedan sin marcar. Prueba: grupo cerrado sin casillas en el DOM.
- Confianza: media (coste visto en el código, sin medir).

### UILOGIC-9 · Baja · interfaz
**«Volver a medir» la nube hace desaparecer el panel entero mientras mide**
- Dónde: `src/features/cloud/useCloudStorage.ts:48-52` (`setData(null)`), `CloudPanel.tsx:39` (`return null`).
- Qué pasa: el panel de Resumen/Explorar no tiene estado de «midiendo».
- Escenario: se pulsa «Volver a medir» (también al cerrar «Liberar espacio»): la sección y el botón enfocado desaparecen durante todo el recorrido de OneDrive y reaparecen de golpe.
- Arreglo propuesto: conservar los datos anteriores con un aviso «Midiendo…». Prueba: `getCloudStorage` diferido y comprobar que la sección sigue.
- Confianza: alta.

### UILOGIC-10 · Baja · interfaz
**La pantalla de fallo de la interfaz se queda sin barra de título**
- Dónde: `src/features/crash/CrashBoundary.tsx:65-77`; `src/app/Shell.tsx:338` (la barra vive dentro de lo que se cayó); `src-tauri/tauri.conf.json:23` (`decorations: false`).
- Qué pasa: el aviso de fallo sustituye a toda la app, barra incluida.
- Escenario: un error al pintar: la ventana no se puede mover, minimizar ni cerrar con el ratón; solo «Recargar» (o Alt+F4). Si el error se repite al recargar, queda atrapada quien no conozca el atajo.
- Arreglo propuesto: pintar `TitleBar` (sin botón de ayuda) en `Crashed`. Prueba: con un hijo que lanza, existe el botón «Cerrar».
- Confianza: alta.

## Dudas (sin confirmar)

- Ajustes: dos cambios muy seguidos parten de la misma copia (`SettingsScreen.tsx:115-124`) y el segundo podría pisar al primero; el backend responde casi al instante, no lo reproduje.
- `ModalDialog`: si el botón enfocado se deshabilita mientras trabaja, el foco cae al `body` y `Tab`/`Escape` dejan de atenderse dentro del diálogo (`ModalDialog.tsx:44-52`); es de accesibilidad, falta probarlo en la app.
- La guía de cinco idiomas (unos 160 KB) entra en el paquete de arranque (`features/help/guide.ts:4-8`); no medí si pesa al abrir.

## Lo que está bien

Escuchas, temporizadores y `requestAnimationFrame` se limpian, también en StrictMode; las respuestas tardías se descartan en casi todos los efectos.
No hay `innerHTML`, `eval` ni enlaces externos libres: la guía y las notas de versión se pintan como elementos de React.
El texto del disco y de internet pasa por `UntrustedText`; el recorrido usa el simulador y no toca el `localStorage` real.

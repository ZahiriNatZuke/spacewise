# Hallazgos: textos de la interfaz en cinco idiomas y documentos al día

Revisado: los cinco catálogos de `src/i18n/` (textos de borrado, riesgo, recuperación y marcadores), `GLOSSARY.md`, `index.tsx`, `format.ts`; textos del motor (`crates/cleaner/src/texts/`), diálogos nativos, `notify.rs`, textos de «qué se pierde» en los cinco idiomas; guía en español completa y la sección 1 en los otros cuatro idiomas; README (es, en), SECURITY (es, en), privacidad (es), firma (es), `contract.json`, `services/reports/README.md`, plantillas de issues, CHANGELOG 0.8.x contra `git log v0.7.1..HEAD`.
No revisado: resto de las guías en/pt/fr/it frase a frase (una prueba compara su estructura), `privacy.en.md` y `signing.en.md` salvo búsquedas, el modelo de amenazas solo por búsquedas (no línea a línea).
Enlaces relativos de README, SECURITY, privacidad, firma, modelo de amenazas y guías comprobados: ninguno roto.

## Hallazgos

### TEXT-1 · Media · interfaz
**La guía (cinco idiomas) y el README dicen que las unidades extraíbles no se limpian y que las de red no se analizan; las dos cosas son falsas**
- Dónde: `docs/guide.es.md:42-43`, `docs/guide.en.md:43-44`, `docs/guide.fr.md` e `it.md` (mismo punto de la sección 1), `docs/guide.pt.md` («Ele não limpa discos removíveis…»), `README.md:16`, `README.es.md:16`
- Qué pasa: el texto dice «No limpia unidades extraíbles (memorias USB)… Las unidades de red, de CD y de RAM no entran en el análisis». El motor limpia las extraíbles NTFS con Papelera, tras confirmación nativa (`crates/scanner/src/volumes.rs:28-29,73-82`, textos `dialog.removable.*`, `drives.removableBinText`), y sí analiza las unidades de red (`volumes.rs:95-100`, `drives.networkText`).
- Escenario: quien tiene una USB NTFS cree que Spacewise nunca tocará nada ahí y luego ve el botón de limpiar; quien tiene una unidad de red cree que no puede analizarla y no lo intenta.
- Arreglo propuesto: reescribir el punto en las cinco guías y los dos README (extraíbles: solo NTFS con Papelera, con confirmación aparte y siempre a la Papelera; red: se analiza, nunca se limpia). Revisar de paso `docs/rules/README.md`, que aún dice que en una USB todos los candidatos son informativos.
- Confianza: alta

### TEXT-2 · Media · interfaz
**La guía afirma que la app no usa la red salvo para buscar versiones; también envía informes de error**
- Dónde: `docs/guide.es.md:39` y el punto equivalente de la sección 1 en `guide.en.md`, `pt`, `fr`, `it`
- Qué pasa: con permiso del usuario, la app envía informes de error a `spacewise-reports.kernelshift.tech`, que los publica en un asunto público de GitHub (`docs/privacy.es.md:79-94`). El README lo dice bien; la sección 1 de la guía no.
- Escenario: alguien que decide por esta frase si acepta la app en un equipo aislado o responde «Enviar siempre» creyendo que no hay envíos.
- Arreglo propuesto: «…salvo para buscar actualizaciones y, solo si lo permites, enviar informes de error», en las cinco.
- Confianza: alta

### TEXT-3 · Media · funcionamiento
**Los avisos de tareas programadas mandan a «Ajustes», pero las tareas se editan en Limpieza → Programar…**
- Dónde: claves `task.needs_approval` (línea 72), `task.brake` (74) y `task.unreadable` (80) de `crates/cleaner/src/texts/{es,en,pt,fr,it}.json`; las usa `crates/cli/src/scheduled.rs`
- Qué pasa: dicen «Ábrela en Ajustes, revisa la vista previa y guárdala de nuevo». La propia interfaz dice «Se configura en Limpieza, con “Programar…”» (`settings.schedule.hint`) y Ajustes solo tiene el enlace `settings.schedule.go`.
- Escenario: una tarea queda frenada, llega el aviso de Windows, el usuario abre Ajustes y no encuentra ni la tarea ni la vista previa.
- Arreglo propuesto: cambiar a «Limpieza → Programar…» en las 15 cadenas; prueba que compare que ningún texto `task.*` nombra Ajustes.
- Confianza: alta

### TEXT-4 · Media · funcionamiento
**El recorrido guiado y el paso de resultado aseguran «Todo queda en la Papelera» aunque la limpieza de ejemplo incluye una herramienta que no pasa por ella**
- Dónde: `src/i18n/{es,en,pt,fr,it}.json` clave `tour.step.clean-bin`; `src/features/tour/script.ts:85-98`; datos de ejemplo en `src/ipc/mock.ts` (candidato `cache-npm`: `method: 'command'`, `preselected: true`)
- Qué pasa: el paso dice «Todo queda en la Papelera. Puedes restaurarlo desde ahí». La limpieza marcada por defecto incluye la caché de npm, que la limpia npm y no se puede deshacer (`cleanup.confirm.hintTool`: «No pasa por la Papelera»).
- Escenario: el usuario aprende en el recorrido que cualquier limpieza se deshace desde la Papelera y luego limpia de verdad con herramientas (vienen marcadas) o como administrador.
- Arreglo propuesto: «Lo que va a la Papelera se puede restaurar desde ahí; lo que limpian las herramientas no» en los cinco catálogos.
- Confianza: alta

### TEXT-5 · Baja · interfaz
**La bienvenida promete que nunca toca documentos, carpetas personales ni Windows**
- Dónde: clave `welcome.never` de los cinco catálogos (`src/i18n/en.json:47`); la guía repite la idea en su sección 1
- Qué pasa: hay reglas que mandan instaladores de `Descargas` a la Papelera, limpiezas de Windows como administrador (temporales, registros, WinSxS, Windows.old), y duplicados y modo experto sobre archivos personales. Además, las herramientas saltan la Papelera sin que el usuario «pida otra cosa» (vienen marcadas).
- Escenario: un usuario nuevo confía en que nada de Descargas ni de Windows puede entrar y marca sin mirar.
- Arreglo propuesto: «Por sí solo no toca tus documentos ni tus fotos. Lo que limpia va a la Papelera; lo que limpian las herramientas y las limpiezas de administrador no se puede recuperar.»
- Confianza: media (depende de cuánto quiera matizar el dueño el texto de bienvenida)

### TEXT-6 · Media · funcionamiento
**Las instrucciones para comprobar la descarga usan un nombre de instalador que no existe**
- Dónde: `README.md:56,67`, `README.es.md:57,68` (`Spacewise-<versión>-setup-x64.exe`); `docs/signing.es.md:44,51` y `signing.en.md:44,51` (`Spacewise-<versión>-setup.exe`)
- Qué pasa: la release 0.8.1 publica `Spacewise_0.8.1_x64-setup.exe` (comprobado con `gh release view v0.8.1`); ninguno de los dos nombres coincide.
- Escenario: el usuario copia el comando `Get-FileHash` y PowerShell dice que el fichero no existe, justo en el paso de seguridad que se le pide antes de saltarse SmartScreen.
- Arreglo propuesto: poner el nombre real en los cuatro documentos (o renombrar el artefacto en la release); prueba que compare el patrón documentado con el de `make-release-files.mjs`. De paso, `signing.*.md` dice que el `SHA256SUMS` lleva firma `.sig` y no se publica ninguna (solo el instalador y el zip la tienen), y que SignPath se valorará «cuando el repositorio sea público», que ya lo es.
- Confianza: alta

### TEXT-7 · Baja · seguridad
**El modelo de amenazas asegura que solo se borra en unidades fijas**
- Dónde: `docs/security/threat-model.md:158` (F4-5) y `threat-model.en.md:151`
- Qué pasa: «Solo se borra en volúmenes de clase «fija»». Las reglas de archivos seguras y de revisar también actúan en extraíbles NTFS con Papelera (`crates/rules/src/policy.rs:58-62`, `volumes.rs:18-21`).
- Escenario: quien revisa la seguridad da por cubierta una superficie de borrado (USB cambiada o preparada) con una defensa que ya no es esa.
- Arreglo propuesto: actualizar F4-5 citando la confirmación nativa y la comprobación de letra y serie (F4-14).
- Confianza: alta

### TEXT-8 · Baja · seguridad
**La política de privacidad no menciona los datos de las tareas programadas, que guardan rutas**
- Dónde: `docs/privacy.es.md:17-30` (tabla «Qué datos guarda») y su versión inglesa; `crates/cleaner/src/scheduled_store.rs:123-145,470-520`
- Qué pasa: en `<datos>\scheduled\` se guardan las tareas, los resultados, un historial y los conjuntos aprobados, con la ruta de cada elemento aprobado. La tabla no los lista y la nota dice dónde aparecen rutas sin nombrarlos.
- Escenario: alguien que quiere saber qué rutas suyas quedan guardadas, o que copia su carpeta de datos para adjuntarla a un aviso, no sabe que están ahí.
- Arreglo propuesto: añadir la fila en los dos idiomas (y decir que «Borrar datos locales» los quita, tras comprobarlo).
- Confianza: alta

### TEXT-9 · Baja · interfaz
**Dos resúmenes dicen «1 borrados» y «1 saltados»**
- Dónde: claves `cleanup.elevated.detail` (`src/i18n/es.json:474`, usada en `src/features/cleanup/ResultsPanel.tsx:359`) y `schedule.result.movedBytes` (`es.json:821`, `LastResult.tsx:23`), y sus equivalentes en pt, fr e it
- Qué pasa: son cadenas sin formas de plural con varios contadores.
- Escenario: una limpieza de administrador con un solo archivo borrado muestra «1 borrados, 0 conservados, 0 con error».
- Arreglo propuesto: formato «Borrados: {deleted} · Conservados: {kept} · Con error: {failed}», que no necesita plural.
- Confianza: alta

## Dudas (sin confirmar)
- El informe de error manda `lang: en` cuando la app está en portugués, francés o italiano (`src-tauri/src/reports/service.rs:78-83`), y la privacidad dice que lleva «el idioma de la app». El contrato solo admite `es` y `en`, así que parece a propósito.
- Los avisos de las tareas programadas incluyen detalles en inglés dentro de un prefijo traducido (`crates/cli/src/scheduled.rs:250-266`); parece a propósito como «detalle técnico».
- El encargo común dice que las reglas solo actúan en unidades fijas; el código permite las de archivos en extraíbles con Papelera (TEXT-1 y TEXT-7 se basan en el código).

## Lo que está bien (máximo 5 líneas)
- Los marcadores `{…}` coinciden entre los cinco catálogos (solo fr repite `{drive}` en una frase, sin daño).
- Los diálogos nativos y los avisos están en los cinco idiomas y distinguen bien Papelera de borrado definitivo.
- El CHANGELOG cubre lo visible publicado desde la 0.7.1; la privacidad describe bien las conexiones de red y el contenido del informe.

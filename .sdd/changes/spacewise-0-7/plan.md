# Plan: In-app help, guided tour and three more languages (0.7.0)

## Approach

Primero los textos base (es, en) y la ayuda, después las traducciones, para no traducir dos veces. La guía se importa en
crudo (`?raw`) y un lector propio y pequeño de Markdown la pinta con React; así no entra otra dependencia ni HTML. Los
textos de reglas en los idiomas nuevos van en `docs/rules/rule-texts.<idioma>.json`, que leen el motor y la interfaz: el
contrato IPC y el formato de las reglas no cambian. El estado de la ventana va en su propio fichero, no en los ajustes.

### La app real mientras corre el recorrido

Sigue montada y escondida (`hidden`), así no pierde análisis, selección ni plan. El recorrido monta otra copia sobre el
simulador, dentro del mismo proveedor de idioma. `src/app/stage.ts` dice en cuál está cada componente: solo la real viste
`<html>` (tema, acento, material), solo la real y visible escucha atajos, y Alt+Espacio lo atiende una sola barra. El
almacenamiento local se cierra durante el ejemplo (`src/lib/profile-storage.ts`). Un fallo dentro del ejemplo termina el
recorrido y no llega al registro de errores. Cada funcionalidad empieza con el ejemplo montado de nuevo en el estado que
declara (`scanned`), así la limpieza terminada del capítulo 5 no estorba al 7.

### Textos e idiomas

- Zonas protegidas: el contrato sigue con es/en; la interfaz las traduce por el último componente de la ruta.
- Motor: `match` exhaustivo sobre los cinco idiomas, sin «si no es español, inglés». Los informes de error en pt, fr e it
  se mandan como `en`: el servicio solo acepta `es` y `en`.
- `settings.json` guarda en `language` uno que la 0.6 entienda (`en`) y el nuevo aparte, para que volver a la 0.6 no tire
  el fichero ni, con él, las carpetas excluidas.
- Privacidad, firma y seguridad solo existen en es y en: pt, fr e it enlazan a la versión inglesa.
- Los avisos de arranque y los filtros de «Guardar como» entran en T5. Los del instalador quedan fuera: el instalador
  entero está solo en inglés (`tauri.conf.json` no instala otros idiomas) y traducir tres frases lo dejaría mezclado.
- Reglas del simulador: usan ids de reglas reales en el ejemplo, para que salgan traducidas.

## Tasks

- [x] T1 — Ventana: cálculo puro, centrado, recuerdo y mínimos (REQ-009)
- [x] T2 — Lector de la guía y panel de ayuda (REQ-001, REQ-002, REQ-003, REQ-005)
- [x] T3 — Ventana pequeña y escala grande, es y en; va antes que el recorrido (REQ-010)
- [x] T4 — Recorrido con driver.js según `design/tour-script.md`, sobre datos de ejemplo (REQ-004, REQ-005, REQ-012)
- [x] T5 — Cinco idiomas en el código y en el motor: lista, detección, reglas, zonas, ventanas nativas, avisos, motivos, comprobador (REQ-006, REQ-007)
- [x] T6 — Traducciones pt, fr, it: catálogo, reglas y guía, un agente por idioma (REQ-006, REQ-007)
- [x] T7 — Revisión de cada idioma por otro agente y correcciones (REQ-008)
- [x] T8 — Matriz completa de tamaños en los cinco idiomas: pantallas, recorrido y ayuda (REQ-010, REQ-012)
- [x] T9 — Versión, CHANGELOG, README, guías y capturas (REQ-011)
- [x] T10 — Todos los comandos del proyecto, recorrido sobre la app compilada y revisión (REQ-001, REQ-004, REQ-007, REQ-009, REQ-012)

## Verification strategy

Los comandos de `.sdd/project.json`, más la matriz de tamaños de `design/tour-script.md` y la app compilada en el escritorio oculto con la política de contenido real.

Prueba del aislamiento (REQ-004): el simulador de fuera no recibe ninguna llamada durante el recorrido, `localStorage` queda
idéntico y la app vuelve con su análisis y su pantalla. La prueba del recorrido falla si se salta un paso. Los enlaces de la
guía: misma estructura en los cinco idiomas y ninguno sin destino.

## Risks and rollback

- driver.js choca con la política de contenido: se ve en la app compilada (T10); la alternativa es su modo `headless`.
- Volver a 0.6: los ajustes siguen siendo legibles (ver «Textos e idiomas»); una prueba lo comprueba.
- Se empezó a programar T1 y T2 antes de aprobar este plan; la revisión llegó después y sus cambios están aplicados aquí.

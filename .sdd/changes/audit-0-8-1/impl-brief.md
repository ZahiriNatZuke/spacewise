# Encargo común de los implementadores

Cambio SDD `audit-0-8-1` del repo `D:\Projects\spacewise`, rama `audit/0-8-1-review`. Tu tarea es una `T<n>` de
`plan.md`; sus requisitos están en `spec.md` y cada uno cita la clave de un hallazgo (`DELETE-1`, `IPC-2`…) cuyo detalle
(fichero, línea, escenario y arreglo propuesto) está en `findings/<parte>.md`. Lee eso primero; no hace falta más contexto.

## Cómo se arregla cada requisito

1. Escribe la prueba que describe el requisito y **mírala fallar** con el código de hoy. Ese fallo confirma el hallazgo.
2. Si la prueba pasa sin tocar nada (el hallazgo no se reproduce), **no cambies el código**: déjalo anotado en tu informe
   como «no se reproduce», con la prueba y lo que viste. No fuerces un arreglo para algo que no falla.
3. Haz el cambio mínimo que la pone en verde. Nada de refactores de paso ni de mejoras no pedidas.
4. Corre las pruebas de tu parte (las de `plan.md`, «Verification») y déjalas en verde, con clippy o eslint limpios.

## Reglas

- **Solo tus ficheros** (los de tu tarea en `plan.md`). Si un arreglo necesita un fichero de otra tarea, no lo toques:
  dilo en tu informe con el cambio exacto que haría falta. El «Contrato entre paquetes» de `plan.md` manda: usa esos
  nombres tal cual.
- **No hagas `git commit`, `git stash`, `git checkout` ni `git restore`**, ni cambies `state.json`: hay otros
  implementadores trabajando en el mismo árbol a la vez. Verás ficheros cambiados que no son tuyos: déjalos.
- **Comandos pesados de uno en uno**: todo `cargo`, `vitest`, `tsc`, `eslint` y `playwright` va con
  `PATH="$HOME/.cargo/bin:$PATH" bash ~/.claude/scripts/turnstile.sh <command>`, que espera su turno (puede tardar
  minutos: usa un `timeout` de 600000 ms en la llamada). Limita cada corrida a tu crate (`cargo test -p <crate>`) o a
  tus ficheros de prueba (`pnpm vitest run <ruta> --maxWorkers=2`); la batería entera la corre la sesión principal.
  Si falla la compilación por un fichero que no es tuyo (otro implementador a medias), espera un minuto y repite; si
  sigue, dilo en el informe y sigue con lo demás.
- **No abras la app** ni ejecutes instaladores, desinstaladores o `spacewise-cli` contra datos reales.
- Código, comentarios y mensajes en inglés. Sin `unwrap`/`expect` fuera de pruebas; `unsafe` solo en módulos `ffi`.
  Sin dependencias nuevas. Colores solo por tokens; nada de columnas automáticas de CSS.
- **Textos de interfaz**: toda clave nueva va en los cinco catálogos `src/i18n/{es,en,pt,fr,it}.json` (base: inglés;
  vocabulario en `src/i18n/GLOSSARY.md`). Otros implementadores editan esos ficheros a la vez: añade cada clave con una
  sola escritura corta (lee el fichero, inserta, escribe, en un mismo `node -e`), nunca con una edición larga a mano, y
  al terminar corre `node scripts/check-i18n-keys.mjs`. Los textos del motor van en `crates/cleaner/src/texts/*.json`.
- **Cambios de interfaz**: tienen que verse bien en tema claro y oscuro; con un fondo fijo (`--color-frame`,
  `--color-win-close-hover`) se usa su tinta pareada.
- Un ajuste que cambie qué se borra va siempre hacia borrar menos. Ante la duda, no borres.
- Nada de secretos ni rutas personales en código, pruebas o informe (usa `%USERPROFILE%\…` en los ejemplos).

## Informe final (tu último mensaje, como mucho 250 palabras)

Por cada requisito de tu tarea: `REQ-NNN · hecho | no se reproduce | pendiente` + la prueba que lo cubre (fichero y
nombre) + una línea de qué cambió. Después: comandos corridos y su resultado real (si algo quedó en rojo, dilo con el
error), ficheros de otras tareas que harían falta, y decisiones que tomaste sin estar en el plan.

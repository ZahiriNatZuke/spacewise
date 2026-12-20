# Encargo de traducción (T6)

Una persona por idioma. Objetivo: que quien no es técnico entienda qué se va a borrar y si lo puede recuperar, igual que
en inglés. Lee primero `src/i18n/GLOSSARY.md`: manda sobre todo lo demás.

Ficheros de cada idioma (`<l>` = pt, fr o it). Ahora son copias del inglés; solo se tocan los de tu idioma:

1. `src/i18n/<l>.json` — textos de la interfaz (1.500 líneas). Mismas claves y orden, mismos `{parámetros}`. Cuando dudes de
   qué quiere decir una frase, mira la misma clave en `es.json` y, si hace falta, dónde se usa (`grep` de la clave en `src/`).
2. `docs/rules/rule-texts.<l>.json` — `name`, `loss` (qué se pierde) y `steps` de 48 reglas.
3. `docs/guide.<l>.md` — la guía. Mismos títulos en número y orden (`## 1.` … `## 10.`, mismos `###`), mismas tablas y
   listas. Los nombres de botones y pantallas son EXACTAMENTE los de tu `<l>.json`. Los enlaces internos `(#...)` usan el
   ancla de tu título (minúsculas, sin signos, espacios → guiones, tildes se quedan). `privacy.en.md`, `signing.en.md` y
   `../SECURITY.md` se quedan apuntando a la versión inglesa. La línea de «versions» de arriba enlaza a la inglesa y dice
   que, si no coinciden, manda la española (`guide.es.md`).

Cómo trabajar: escribe cada fichero por partes con Write/Edit o un script de Node con los textos ya traducidos por ti. No uses
traductores externos ni modelos locales para los textos: se nota y aquí una frase mal traducida hace que alguien borre lo que
no quería. Los botones, cortos: caben en el mismo sitio que en inglés (hasta un 30 % más largos).

Comprobar al terminar cada fichero: `node scripts/check-i18n-keys.mjs` sin líneas de tu idioma (las de otros no son cosa tuya)
y `pnpm prettier --write` de tus tres ficheros. No hagas commit ni push, no toques nada más, no dejes procesos abiertos.

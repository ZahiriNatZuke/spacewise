# Encargo de revisión de una traducción (T7)

No tradujiste tú. Objetivo: encontrar dónde la traducción literal rompe el contexto o lo que la app quiere decir, y corregirlo.
Manda `src/i18n/GLOSSARY.md`. Base: inglés (`en.json`, `docs/rules/disk-rules-seed.json` campos `_en`, `docs/guide.en.md`); si el inglés es
ambiguo, aclara el sentido con `es.json` y con el sitio de `src/` donde se usa la clave.

Compara TODAS las claves, por tramos, inglés y traducción juntos (un script de Node que imprima `clave | en | <l>`). Mira por este orden:

1. **Daño**: borrar frente a mover a la Papelera, «para siempre», «se puede recuperar», «hasta», «vuelve solo», negaciones, lo
   que pide permisos, lo que hace la tarea programada. Un error aquí es grave.
2. **Sentido**: verbo o sustantivo equivocado (inglés «scan», «free», «back», «clean», «light»), sujeto cambiado, calcos.
3. **Nombres**: los de Windows en ese idioma y los de botones y pantallas: el mismo en la interfaz, el recorrido y la guía.
4. **Concordancia** de género y número con lo que entra en cada `{parámetro}`, y plurales.
5. **Tono y tamaño**: natural, cercano, sin jerga; botones cortos.

Corrige directamente en los tres ficheros del idioma. No toques nada más, ni hagas commit. Al final: `node scripts/check-i18n-keys.mjs`
sin líneas de tu idioma, `pnpm prettier --write` de los tres y `pnpm vitest run --maxWorkers=2 src/features/help/guide.test.ts`
(con `bash ~/.claude/scripts/turnstile.sh` delante) sin fallos de tu idioma.

Informe en español: tabla `clave | antes | después | por qué` solo de lo grave y de sentido, número de los demás cambios, y las dudas
que necesiten a una persona nativa.

# Reglas de limpieza (`disk-rules-seed.json`)

Este documento explica el formato del fichero `docs/rules/disk-rules-seed.json`, que es la lista de reglas que
Spacewise usa para encontrar espacio recuperable. Está pensado para quien mantiene el seed o revisa una regla
nueva. El uso normal de la app se explica en la guía de usuario (`docs/guide.es.md`).

## Qué es el seed

Es un array JSON con una entrada por regla. Cada regla describe una carpeta o un tipo
de archivo que suele ocupar espacio y que se puede recuperar sin perder nada importante. El seed es la fuente de
verdad: el código lo valida con `build.rs` y los tests fijan los recuentos. Cambiar una regla obliga a actualizar
el test y la especificación a la vez.

## Campos de cada regla

| Campo | Tipo | Significado |
| --- | --- | --- |
| `id` | texto | Identificador estable en kebab-case (por ejemplo `uv-cache`). No se cambia una vez publicado. |
| `name_es` / `name_en` | texto | Nombre que se muestra en cada idioma. |
| `category` | texto | Grupo para la vista de la app (caché de desarrollo, sistema, navegador, etc.). |
| `path_patterns` | array de patrones | Rutas donde buscar la regla. Ver «Patrones» más abajo. |
| `risk` | `seguro`, `revisar` o `peligroso` | Cuánto cuidado pide borrar. `peligroso` nunca es accionable. |
| `method` | `delete`, `recycle` o `command` | Cómo se libera el espacio (ver abajo). |
| `command` | texto | Para `command`: el comando oficial tal como se muestra al usuario. Para `delete`/`recycle` puede ir vacío. |
| `program` | texto | Ejecutable que la app lanza para una regla `command` ejecutable (por ejemplo `uv`). |
| `argv` | array de texto | Argumentos fijos que se pasan a `program`. No pasan por una shell ni se concatenan. |
| `also_cleans` | array de carpetas | Opcional, solo con `program`: otras carpetas que esa herramienta vacía además de `path_patterns`. Forma `%VARIABLE%\carpeta`, sin comodines ni marcadores. No suman al tamaño; si alguna guarda algo excluido o una carpeta protegida, la herramienta no se ejecuta. |
| `requires_admin` | booleano | `true` si la limpieza necesita permisos de administrador. |
| `regenerates` | booleano | `true` si la herramienta o la app vuelven a crear lo borrado sin pérdida. |
| `notes` | texto | Explicación para el usuario y advertencias (por ejemplo el tamaño engañoso de los hardlinks). |
| `keep_newer_than_hours` | número | Solo en reglas de archivos sin comodines: lo que está justo dentro de la carpeta y es más nuevo que esas horas se queda (`crates/rules/src/recent.rs`). Hoy solo `user-temp`, con 24. |
| `guide_only` | booleano | Si es `true`, la app muestra el `command` para copiarlo y no lo ejecuta. Ausente equivale a `false`. |

## Métodos

- **`delete`** y **`recycle`**: el motor de limpieza quita directamente los archivos de las rutas que cumplen
  los patrones. Por defecto van a la Papelera de Windows; el borrado definitivo solo existe en el caso descrito
  en «Borrado definitivo». Excepción: en `user-temp`, lo creado o cambiado en las últimas 24 horas se conserva.
- **`command`**: la app ejecuta `program` con `argv` fijo, sin pasar por `.cmd` ni por una shell. Si
  `guide_only` es `true`, no ejecuta nada: solo muestra `command` para copiar.

## Riesgo y accionabilidad

- Una regla es **accionable** sin elevar si no requiere administrador y su riesgo es `seguro` o `revisar`, y solo actúa
  sobre candidatos de unidades fijas y, solo las reglas `delete` y `recycle`, de unidades extraíbles NTFS con la Papelera
  activa (siempre a la Papelera, tras una confirmación que nombra la unidad y sin nada marcado). En las demás extraíbles y
  en las unidades de red todos los candidatos son informativos.
- Las reglas `requires_admin` se ejecutan con el ayudante elevado, tras una confirmación nativa y la UAC. Qué hace cada
  una está compilado en `crates/rules/src/elevated.rs`: una regla que no esté en esa tabla es informativa. Hoy son 13;
  `prefetch`, `package-cache` y `pagefile` quedan fuera porque son peligrosas y no hay una herramienta oficial que las
  limpie.
- Las demás reglas `peligroso` son informativas: muestran tamaño y explicación, pero no tienen botón de ejecutar.
- Las reglas `command` con `guide_only` solo muestran su texto para copiar.

## Borrado definitivo

El borrado definitivo (sin Papelera) se ofrece solo si se cumplen **todas** estas condiciones:

1. Método `delete` o `recycle`.
2. `risk` = `seguro` y `regenerates` = `true`.
3. No requiere administrador (es decir, la regla es accionable).

Las reglas de método `command` nunca lo ofrecen, porque ejecutan la herramienta y es ella la que borra. En la
versión actual del seed son 13 las reglas que cumplen las tres condiciones. Cualquier otra regla va siempre a la
Papelera. El paso de confirmación está en la guía de usuario.

## Patrones de ruta

Un patrón es una cadena con separadores `\`. El lenguaje es deliberadamente pequeño (ver `crates/rules/src/pattern.rs`):

- `%VAR%` es una variable de entorno, por ejemplo `%LOCALAPPDATA%` o `%USERPROFILE%`. Nunca se escriben rutas
  literales de un usuario concreto.
- `{Projects}` y `{SteamLibrary}` son marcadores de una lista cerrada. Son sensibles a mayúsculas. Un
  `{nombre}` que no esté en la lista se trata como texto literal.
- `{Drive}` solo vale como prefijo (`{Drive}\.pnpm-store\v*`): se expande a una ruta por cada unidad fija (`C:\...`,
  `D:\...`). Nunca puede ser la raíz de una unidad: tras él hace falta al menos una carpeta.
- `*` sustituye cero o más caracteres dentro de un mismo componente de ruta y nunca cruza un `\`.
- `**`, `?`, las alternativas `{a,b}`, `%%` y un `%` sin cerrar **no son válidos** y hacen que el seed falle al
  validarse.
- Otras llaves son caracteres normales. Por ejemplo, `%LOCALAPPDATA%\wsl\{*}\ext4.vhdx` busca una carpeta que
  empieza por `{` y acaba en `}`.

Ejemplo válido: `%LOCALAPPDATA%\uv\cache`.

## Cómo añadir o cambiar una regla

1. Comprueba la herramienta o la ruta en una máquina de prueba y anota el tamaño exacto.
2. Si el espacio se comparte con hardlinks, explícalo en `notes` y mide sin contar dos veces el mismo archivo.
3. Usa solo `%VARIABLE%` y marcadores de la lista cerrada.
4. Si la limpieza es un comando oficial, usa `command` con `program` y `argv` fijos, o déjala como `guide_only`.
   Comprueba qué carpetas vacía el comando y pon en `also_cleans` las que no estén en `path_patterns`.
5. Ejecuta los tests de reglas y el validador del seed antes de abrir el cambio. Si cambia un recuento, actualiza
   también la especificación.
6. No añadas rutas que contengan nombres de personas, inventarios reales ni datos del equipo de nadie.

## Seguridad del seed

El seed solo describe qué buscar. Las protecciones (zonas protegidas que nunca se limpian, comprobación de enlaces
y cambios entre la vista previa y la limpieza, y la lista de ejecutables que la app puede lanzar) están en el
motor, no en el seed, así que una regla nueva no puede saltárselas. Ver `docs/security/threat-model.md` para el
modelo completo.

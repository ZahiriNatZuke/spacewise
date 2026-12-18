# Encargo: motor de ajustes, apariencia, Acerca de e informes de error

Tareas T8, T9, T10 y T15 del plan, solo la parte de Rust y su contrato con la interfaz. Requisitos: REQ-009 a REQ-013, REQ-015 y REQ-017.

## Ajustes, formato 6

Campos nuevos con valor por defecto: `accent: "spacewise" | "windows"`, `crash_reports: "ask" | "always" | "never"`,
`material: "solid" | "mica" | "acrylic"`. Los primeros de cada lista son los de fábrica. Un fichero 5 se conserva entero.

## Comandos y eventos

| Nombre | Entrada | Respuesta |
| --- | --- | --- |
| `get_appearance` | — | `AppearanceDto` |
| evento `appearance://changed` | — | `AppearanceDto` |
| `get_about` | — | `AboutDto { version, install: "installed" \| "portable", windows_build, arch }` |
| `open_link` | `link: "repo" \| "bug" \| "idea" \| "license"` | — |
| `get_crash_reports` | — | `CrashReportsDto { available, permission, reports: [{ id, kind, payload }] }` |
| `answer_crash_reports` | `answer: "once" \| "always" \| "never"`, `ids` | `CrashReportsDto` |
| `set_crash_permission` | `permission` | `CrashReportsDto` |
| `record_ui_crash` | `kind: "render" \| "error" \| "rejection"` | — |
| evento `crash://pending` | — | `CrashReportsDto` |

`AppearanceDto { accent: "#rrggbb" | null, material: "solid" | "mica" | "acrylic", blocked: null | "windows" | "transparency" | "contrast" }`:
`accent` es el color de Windows ahora, `material` lo que está puesto de verdad y `blocked` por qué no se puede poner otro.
`payload` es el JSON exacto que saldría, con sangría, para enseñarlo entero.

## Material

- La ventana se crea transparente y la página pinta su fondo. `set_effects` se traga los errores: se mira antes la compilación
  (22621 o más), `EnableTransparency` y el contraste alto. Se aplica antes de enseñar la ventana, al guardar ajustes y cuando Windows
  avisa de un cambio. Claro u oscuro según el tema elegido en la app; con «sistema», según Windows.
- Nada de permisos de ventana nuevos para la página.

## Informes

- Contrato: `services/reports/contract.json`. Las pruebas de Rust lo leen: los válidos se construyen y los inválidos se rechazan.
- La dirección entra al compilar con `option_env!("SPACEWISE_REPORTS_URL")`, solo `https`. Sin ella `available` es falso, no se guarda
  nada y no se enseña nada.
- El aviso de pánico solo escribe un fichero, sin candados, red ni ajustes. `fail_to_start` usa el mismo generador. El mensaje solo
  puede ser texto fijo (`&'static str`) o una plantilla conocida de Rust con números; si no, `message omitted`. El lugar es relativo
  al proyecto o `dep:<nombre>`; nunca una ruta del equipo que compila.
- Como máximo 5 informes. El permiso se relee justo antes de cada envío. `once` envía lo enseñado y, si falla, se reintenta una vez
  en el siguiente arranque. `never` borra lo pendiente. 202 y 4xx definitivos borran; 410 borra; 429, 5xx y sin red dejan el reintento.
- Con los ajustes rechazados o de solo lectura, la elección vale para la sesión y no reescribe el fichero.
- Sin redirecciones, con tope de 15 s, sin cookies, con `User-Agent: spacewise` y nada más que identifique.
- «Borrar datos locales» borra también los informes, aunque haya un envío en curso.

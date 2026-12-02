# Skills de diseño de UI para Spacewise (Tauri 2 + React + TS)

Investigación del 2026-12-02. Solo lectura: no se instaló ni ejecutó nada de terceros. Estrellas y fechas salen de la API de GitHub; el contenido, de los SKILL.md y de los árboles de ficheros de los repos. Las estrellas parecen muy altas en todos los repos; se anotan tal cual las devuelve la API.

## 1. Ya instalado

| Pieza | Qué aporta |
|---|---|
| `anthropic-skills:impeccable` + agentes `impeccable-*` | Diseño, crítica, pulido, animación, accesibilidad, copy UX y DESIGN.md/tokens. Cubre casi todo el terreno. |
| `dataviz` | Gráficos: paleta validada, marcas, leyendas, tooltips, claro/oscuro. Clave para la barra por categorías, el sunburst y el treemap. |
| Plugin `frontend-design` (marketplace oficial, presente en `~/.claude/plugins/marketplaces/claude-plugins-official/plugins/frontend-design`, **no instalado**) | Un SKILL.md de 71 líneas sobre dirección estética y tipografía. Está disponible, pero no activo. |
| Otros plugins activos | `pyright-lsp`, `hyperframes` (vídeo), `lookout`, `warp`, `local-delegate`. Ninguno es de diseño de UI. |

## 2. Candidatas de terceros

| # | Candidata | URL | Autor | Estrellas | Último push | Licencia |
|---|---|---|---|---|---|---|
| 1 | frontend-design (oficial) | github.com/anthropics/claude-code (plugins/frontend-design) y github.com/anthropics/skills | Anthropic | 157.8k / 203.5k | 2026-12-02 / 2026-12-01 | Apache-2.0 en el plugin; el repo no declara licencia |
| 2 | ui-ux-pro-max | github.com/nextlevelbuilder/ui-ux-pro-max-skill | nextlevelbuilder | 157.3k | 2026-12-02 | MIT |
| 3 | taste-skill (design-taste-frontend) | github.com/Leonxlnx/taste-skill | Leonxlnx | 124.5k | 2026-11-26 | MIT |
| 4 | Skills de Emil Kowalski (animate, apple-design, emil-design-eng, review-animations, break-ui...) | github.com/emilkowalski/skills | Emil Kowalski (Linear, Sonner, Vaul) | 62.1k | 2026-11-29 | MIT |
| 5 | shadcn skill | github.com/shadcn-ui/ui (skills/shadcn) | shadcn | 129.8k | 2026-12-02 | MIT |
| 6 | web-design-guidelines | github.com/vercel-labs/agent-skills | Vercel Labs | 35.3k | 2026-11-20 | sin licencia declarada |
| 7 | Toolkit de recursos de diseño frontend | github.com/wilwaldon/Claude-Code-Frontend-Design-Toolkit | wilwaldon | 1.4k | 2026-12-02 | sin licencia |
| 8 | Listas «awesome» (solo para descubrir) | github.com/ComposioHQ/awesome-claude-skills (80.8k, push 2026-09), github.com/VoltAgent/awesome-agent-skills (37.7k), github.com/travisvn/awesome-claude-skills (16k, abandonada desde abril) | varios | | | |

Comparativas leídas solo por título y resumen del buscador (no verificadas a fondo): subframe.com, paralect.com, boardui.com, keyframery.com. Coinciden en: un solo «motor de estilo» (taste o ui-ux-pro-max), Emil para el movimiento, shadcn si se usa shadcn y Vercel como revisión.

## 3. Evaluación

| Candidata | Qué incluye | Solapa con impeccable | Riesgos | Encaje en escritorio/Tauri |
|---|---|---|---|---|
| frontend-design | Un SKILL.md corto, sin scripts ni hooks. | Alto: misma idea (dirección estética, evitar lo genérico). | Mínimo (solo texto, oficial). | Bueno, pero redundante. |
| ui-ux-pro-max | SKILL.md largo (~659 líneas), base de estilos, paletas, fuentes y gráficos, y scripts Python (`search.py`, validadores de tokens, generadores de slides, logos e imágenes). | Medio-alto (paletas, tipografía, tokens). | Ejecuta Python; un script descarga imágenes de Pexels (red); instalación por CLI/npx. Contexto pesado. Un catálogo de estilos puede dar justo el aspecto genérico que se quiere evitar. | Medio: orientado a web y landings, aunque trae stacks React, Tailwind y shadcn. |
| taste-skill | SKILL.md, componentes JS `fx-*`, fondos, mapas y globos, scripts `.mjs` (gate, checker) e `install.sh`. | Alto, con enfoque distinto: webs de empresa y landings con fotos reales y shaders. | **Hook `Stop` en el frontmatter** que ejecuta `gate.mjs` (timeout 600 s) con Node y Chrome; `install.sh` con `rm -rf` y enlaces. Lo más intrusivo de la lista. | Malo: «sitios de empresa», no apps de escritorio. |
| Emil Kowalski | Unas 20 skills de solo texto (animación, rendimiento de animación, gestos, `apple-design`, revisión y eliminación de animaciones); en el árbol no hay scripts ni hooks (solo `performance-cheatsheet.md`). Algunas son manuales (`disable-model-invocation`). | Bajo: impeccable anima en general; Emil es específico y de criterio fino (duraciones, easing, origen de popovers, movimiento reducido). | Bajo (solo markdown). Varias skills son de Swift/Expo y sobran. | Muy bueno: `apple-design` y las micro-interacciones encajan con el estilo macOS. |
| shadcn | SKILL.md de la propia librería (buscar, añadir y componer componentes). | Ninguno (es de componentes, no de diseño). | Bajo; puede ejecutar `npx shadcn` (paquetes de terceros) por orden del agente. Solo útil si el proyecto usa shadcn/ui. | Bueno si se adopta shadcn (Tailwind + Radix funcionan en Tauri). |
| web-design-guidelines | Reglas de revisión empaquetadas en `references/command.md` (dice expresamente no traerlas de la red; origen fijado por SHA). | Bajo-medio con `impeccable audit`. | Bajo. Pensado para web: algunas reglas no aplican a escritorio. | Medio: sirve de lista de comprobación de accesibilidad, foco y formularios. |
| Toolkit wilwaldon | Lista de enlaces y trucos de CLAUDE.md. | n/a | No es una skill; sin licencia ni auditoría. | Solo para consultar. |

Toda skill de terceros son instrucciones que el agente sigue; las que traen scripts u hooks (ui-ux-pro-max, taste-skill) amplían la superficie de ejecución. Se revisaron los árboles de ficheros y cabeceras, no cada script línea a línea. Antes de instalar cualquiera, hay que leer su SKILL.md y scripts en el commit exacto.

## 4. Recomendación

Como máximo dos, además de impeccable y dataviz:

1. **Skills de Emil Kowalski (solo las de web)**: movimiento y detalle de interacción (`emil-design-eng`, `animation-performance`, `review-animations`, `apple-design`). Son solo texto, MIT, y complementan a impeccable en lo que más hace que una UI parezca hecha por una persona. Ignorar las de Swift y Expo.
2. **shadcn skill, condicionada**: solo si se decide usar shadcn/ui como base de componentes. Si los componentes son propios, no instalarla.

Descartadas: `taste-skill` (orientada a landings y con hook `Stop` que corre un gate de hasta 10 minutos), `ui-ux-pro-max` (pesada, Python con red y catálogo de estilos que tiende a lo genérico) y `frontend-design` (redundante con impeccable). `web-design-guidelines` queda como opcional de revisión: sus reglas se pueden leer una vez y pasar a una checklist sin instalar nada.

### Cómo combinarlas sin pisarse
- **impeccable manda en dirección, jerarquía, color, tipografía y DESIGN.md.** Lo de Emil entra después, en la fase de pulido y animación: `impeccable animate` decide qué animar y Emil, cómo (duración, easing, estados de pulsación, movimiento reducido).
- **dataviz manda en los gráficos** (barra por categorías, sunburst, treemap): los colores salen de su paleta; Emil solo aporta transiciones de entrada y hover.
- Mantener las de Emil en modo manual (invocarlas por nombre) para que no compitan con las skills automáticas de impeccable.
- Si hay conflicto, gana el DESIGN.md del proyecto.
- Fijar versión (commit) al instalar y no activar actualización automática.

# Result review: In-app help, guided tour and three more languages (0.7.0)

## Review level

<!-- Level: quick (1 judge), standard (2 judges) or deep (2 judges + security reviewer + compatibility).
Minimum: standard for lite, deep for standard. The diff may raise the level, never lower it.
Judges: the judge names separated by commas or semicolons; their count must reach the level's minimum,
for example "Judges: result-reviewer-1, result-reviewer-2". -->

- Level: deep
- Judges: conformidad-1, adversarial-2
- Security reviewer: yes
- Verdict: conforms-with-notes

## Specification comparison

Revisión de resultado (Opus, contexto limpio, solo lectura) y de seguridad (Opus), 2026-12-20. Primera pasada: `revise`.
Segundo juez, adversarial y sin ver esta revisión: `conforms-with-notes`, con siete notas corregidas.

| Requirement | Result |
| --- | --- |
| REQ-001, 002, 003, 006, 008, 010, 011, 012 | Cumplen; evidencia en `verification.md` |
| REQ-004, 005 | Cumplen tras corregir el teclado del recorrido |
| REQ-007 | Cumple tras pasar a los catálogos los avisos que seguían fijos |
| REQ-009 | Cumple tras pasar el mínimo a píxeles lógicos |

## Findings

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| F1 | Cualquier tecla salvo Tab cerraba el recorrido, también Enter | sí | — | confirmed | Corregido; prueba del recorrido entero con teclado |
| F2 | Avisos de tareas programadas con frases fijas en español o inglés | sí | — | confirmed | Corregido; 12 textos nuevos en cinco idiomas y prueba |
| F3 | Mínimo de la ventana en píxeles de la pantalla inicial | sí | — | confirmed | Corregido: mínimo lógico |
| F4 | Maximizada en otra pantalla, reabría en la anterior | sí | — | confirmed | Corregido; `corner_on` con prueba |
| F5 | No se guarda el sitio en la actualización portable | sí | — | suspected | Descartado, y el juez lo retiró: termina al arrancar, antes de que exista la ventana |
| F6 | El recorrido no esperaba al vaciado de la Papelera | sí | — | confirmed | Corregido |
| F7 | Instalador solo en inglés | sí | — | confirmed | Fuera de alcance, motivo en `plan.md` |
| F8 | La comprobación de versión callaba si faltaba un sitio | sí | — | confirmed | Corregido |
| S1 | Las limpiezas de administrador decían «no borra nada aquí» | — (seguridad) | — | confirmed | Corregido en las 13 reglas y cinco idiomas, con prueba |
| A1 | Al salir del recorrido, el Resumen podía perder las cifras de otro día | — | sí | confirmed | Corregido: el perfil se decide por el lugar en el árbol, no con una variable global; pruebas unitaria y de navegador |
| A2 | Minimizada desde maximizada y cerrada, abría sin maximizar | — | sí | confirmed | Corregido; comprobado en la app compilada |
| A3 | El botón «?» abría la ayuda bajo un diálogo | — | sí | confirmed | Corregido, con prueba |
| A4 | El recorrido se ofrecía mientras se buscaban o enviaban duplicados | — | sí | confirmed | Corregido |
| A5 | Escape no cerraba la ayuda con el foco en la pantalla | — | sí | confirmed | Corregido, con prueba |
| A6 | El recorrido se quedaba con Alt+Espacio y Alt+F4 | — | sí | confirmed | Corregido |
| A7 | Motivos en español dentro de avisos en otro idioma | — | sí | confirmed | Corregido: aviso completo en los cinco idiomas y el motivo como detalle técnico |

Segunda pasada (2026-12-20): `pass`. Notas: el texto de `docker-vhdx` aclara ahora que el comando de Docker vacía su caché;
el error de uso de `spacewise-cli` se guarda en inglés y no sale como aviso (aceptado).

## Translation reviews (REQ-008)

Cada idioma lo leyó entero, texto a texto junto al inglés, un agente (Opus) distinto del que tradujo (Sonnet).

| Idioma | Correcciones | Errores de borrar o recuperar | Ejemplos de sentido corregidos |
| --- | --- | --- | --- |
| Portugués | 56 | Ninguno | «nunca marcado por você»; «trocar seus programas» |
| Italiano | 65 | Ninguno | «A cosa serve il disco»; faltaba una negación en «scrive quasi nulla» |
| Francés | unas 45 | Ninguno | «Demande l’administrateur»; «Corbeille activée sur» |

## Required follow-up

- Ninguno que bloquee. Límites conocidos en `verification.md`.

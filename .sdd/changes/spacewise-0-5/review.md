# Result review: Spacewise 0.5.0: comentarios de interfaz, NuGet, Acerca de y reportes a GitHub

## Review level

- Level: deep
- Judges: result-reviewer-1, result-reviewer-2
- Security reviewer: yes
- Verdict: conforms-with-notes

El primer juez dio `does-not-conform` por F-01; está corregido con su prueba. La revisión de seguridad cubrió los informes,
los enlaces, la apariencia y el servicio. El segundo juez leyó solo una parte: lo que dejó sin ver lo cubren las pruebas
ejecutadas en `verification.md`.

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | yes | yes | Leído `child_env.rs` y su prueba con el entorno heredado |
| REQ-002 | yes | yes |  |
| REQ-003 | yes | yes | Medido en todas las pantallas con `e2e/buttons.spec.ts` |
| REQ-004 | yes | yes | Prueba del orden añadida tras la revisión |
| REQ-005 | yes | yes |  |
| REQ-006 | yes | yes |  |
| REQ-007 | yes | yes |  |
| REQ-008 | yes | yes |  |
| REQ-009 | yes | yes |  |
| REQ-010 | yes | yes |  |
| REQ-011 | yes | yes |  |
| REQ-012 | yes | yes | Salvo el fallo previo a conocer la carpeta de datos (F-05) |
| REQ-013 | yes | yes | Corregido F-01 a F-04 |
| REQ-014 | yes | yes | El envío hasta GitHub espera al token |
| REQ-015 | yes | yes |  |
| REQ-016 | yes | yes |  |
| REQ-017 | yes | yes | Aplicación real; sin ver el material pintado |
| REQ-018 | yes | yes |  |

## Findings

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| F-01 | Un fallo del motor con la app viva no enseñaba el aviso hasta reiniciar | blocks | - | confirmed | Corregido: el gancho deja una marca y un hilo avisa; prueba en `ipc/tests/reports.rs` |
| F-02 | Con «Siempre», el error salía en el siguiente arranque | minor | - | confirmed | Corregido: sale en el momento, cinco por sesión como mucho |
| F-03 | Ajustes enseñaba un permiso viejo al responder al aviso | minor | - | confirmed | Corregido con prueba |
| F-04 | Aviso falso de «no se pudo guardar» tras borrar los datos | minor | - | confirmed | Corregido con prueba |
| F-05 | El fallo al proteger la carga de bibliotecas no deja informe | minor | - | confirmed | Aceptado: todavía no se conoce la carpeta de datos; sale el mensaje de error |
| F-06 | Sin prueba del orden de la barra lateral | - | minor | confirmed | Añadida en `src/app/navigation.test.tsx` |
| F-07 | «Nunca» se deshacía al guardar otro ajuste (seguridad, alta) | - | - | confirmed | Corregido en el motor con prueba |
| F-08 | Un reintento salía tras volver a «Preguntar» (seguridad, media) | - | - | confirmed | Corregido con prueba |
| F-09 | Cualquiera podía agotar el cupo o publicar texto (seguridad, media) | - | - | confirmed | Reducido: solo mensajes conocidos, tope por hora, IPv6 por /64; resto aceptado en el modelo de amenazas |
| F-10 | Intentos sin cupo con GitHub caído; guardado fallido sin aviso; carrera antes de enviar (seguridad, bajas) | - | - | confirmed | Corregidos |

## Required follow-up

- Guardar el token de GitHub en el servicio y hacer un envío real (T14).

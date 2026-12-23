# Hallazgos: lo que sale a la red y la cadena de publicación

Revisado: `src-tauri/src/updater.rs`, `updater_ipc.rs`, `portable_update.rs`, `src-tauri/src/reports/` (`model.rs`, `service.rs`), `services/reports/` (código, configuración y pruebas del registro), los cinco flujos de `.github/workflows/`, `.github/ISSUE_TEMPLATE/`, `scripts/release/`, `scripts/signing/`, `scripts/updater/generate-key.ps1`, `src-tauri/nsis/`, `scripts/check-{workflows,signing-key,exact-versions,personal-paths,nsis-exec}.mjs`, `deny.toml`, `pnpm-workspace.yaml`, `.npmrc`, `.gitleaks.toml`, y el código del plugin `tauri-plugin-updater` 2.14.1 que usa la app. No revisado: `scripts/portable/test-portable.ps1`, `scripts/installer/test-update-hook.ps1`, `check-i18n-keys.mjs` (prioridad menor) y las puntuaciones de Socket o avisos en vivo de las dependencias. Las herramientas `local_*` no estaban disponibles: todo se leyó directamente.

## Hallazgos

### NET-1 · media · seguridad
**La versión instalada acepta un instalador antiguo presentado como versión nueva**
- Dónde: `src-tauri/tauri.conf.json:33-41` (falta `requireSignedVersion`); `src-tauri/src/updater_ipc.rs:271-279`; `.github/workflows/release.yml:182` (firma sin versión); `src-tauri/nsis/installer.nsi:341`
- Qué pasa: `latest.json` no va firmado, y la firma del instalador solo cubre sus bytes. El plugin compara la versión anunciada con la firmada solo si la firma la lleva, y sin `requireSignedVersion` acepta una firma que no la lleve (`tauri-plugin-updater` 2.14.1, `updater.rs:1925-1939`; su `config.rs` describe este mismo ataque). La portable sí exige el nombre del zip, que incluye la versión (`portable_update.rs:107-115`); el instalador no tiene esa comprobación.
- Escenario: alguien que pueda cambiar los ficheros de una release (sin la clave de firma) publica un `latest.json` con `version: 9.9.9` y la dirección y la firma, públicas, de un instalador antiguo. La app lo ofrece como nuevo, la firma es válida e instala la versión vieja con sus fallos. Contradice la mitigación F2-2 del modelo de amenazas («nunca se instala una versión igual o anterior»).
- Arreglo propuesto: tras `update.download()`, comprobar también en Rust el comentario firmado (`file:` igual a `Spacewise_<versión>_x64-setup.exe`), como ya hace `verify_package`, y solo entonces `update.install()`. Es compatible con las firmas ya publicadas. A mayores, firmar con la versión y activar `requireSignedVersion`. Prueba: firma válida de otro instalador con versión anunciada superior → rechazada.
- Confianza: alta. Comprobado en el `latest.json` publicado de la 0.8.1: el comentario firmado lleva `file:` pero no `version:`

### NET-2 · media · funcionamiento
**La descarga de la actualización no se ve y puede quedarse colgada para siempre**
- Dónde: `src/features/update/UpdateDialog.tsx` (`if (confirming) return null`); `src-tauri/src/updater_ipc.rs:216-227, 274-278, 314-317`
- Qué pasa: el diálogo se oculta al pulsar «Instalar» y solo vuelve cuando termina `installUpdate()`, que incluye la descarga completa. El texto «Descargando…» (`update.staging`) nunca llega a verse. Además, el límite de 20 s vale solo para la comprobación: el plugin devuelve el paquete con `timeout: None` (`updater.rs:735`), así que la descarga no tiene tope ni de tiempo total ni de inactividad.
- Escenario: la persona acepta en el diálogo nativo y la red se corta sin cerrar la conexión. No hay progreso, ni error, ni forma de cancelar; la petición no termina. Con red lenta y buena, la app instalada se cierra de golpe minutos después sin haber mostrado nada.
- Arreglo propuesto: avisar a la interfaz cuando la confirmación nativa ya se respondió (evento) y volver a pintar el diálogo con «Descargando…» y progreso; poner un tope de inactividad con `configure_client(|c| c.read_timeout(..).connect_timeout(..))`. Pruebas: el diálogo reaparece durante la descarga; un servidor local que deja de enviar acaba en error.
- Confianza: alta

### NET-3 · baja · seguridad
**El servicio de informes publica texto elegido por cualquiera en el título de los asuntos**
- Dónde: `services/reports/src/validate.mjs:21-23`; `services/reports/src/issue.mjs:9-11`
- Qué pasa: solo `message` se limita a una lista conocida. `place` admite cualquier `crates/<texto>.rs:N` (hasta 160 caracteres) o `dep:<texto>` (64), y la versión un sufijo libre de 20. Los dos van en el título, fuera del bloque de código. El modelo de amenazas (F10-4) y el README afirman que solo se publican mensajes conocidos.
- Escenario: `POST` con `place: "crates/insulto-o-anuncio-aqui.rs:1"` crea un asunto público con ese texto en el título; hasta 10 por hora y 50 al día. No permite menciones ni enlaces con formato: los caracteres están acotados. El gasto del cupo ya está aceptado; el texto ajeno publicado, no.
- Arreglo propuesto: aceptar en el servicio solo las carpetas reales del proyecto y dejar el título genérico (`[panic] crash report <8 cifras de la huella>`), con el lugar solo dentro del bloque. Prueba: un lugar desconocido no aparece en el título.
- Confianza: alta

### NET-4 · baja · seguridad
**Las comprobaciones de los flujos dejan pasar formas sencillas de saltárselas**
- Dónde: `scripts/check-signing-key.mjs:59`; `scripts/check-workflows.mjs:134, 145`
- Qué pasa: `check-signing-key` solo analiza los trabajos que nombran `TAURI_SIGNING_PRIVATE_KEY`; la regla contra `toJSON(secrets)` y `secrets: inherit` está dentro de ese filtro y no actúa en un trabajo que no escriba el nombre. `check-workflows` no reconoce claves entre comillas (`"contents": write`) ni pasos en línea (`- { uses: x@v1 }`), y no mira `pull_request_target`. Además, `check-exact-versions.mjs:75-91` solo lee `[workspace.dependencies]` del `Cargo.toml` raíz: una dependencia escrita en el de un crate, como `reqwest` en `src-tauri/Cargo.toml:34` (hoy exacta), no se comprueba.
- Escenario: un trabajo con `environment: release`, `ALL: ${{ toJSON(secrets) }}` y `pnpm install` entrega la clave a código de terceros y `check:scripts` sigue en verde. Hoy ningún flujo lo hace: es una barrera que no protege, no una fuga.
- Arreglo propuesto: aplicar `toJSON(secrets)` y `secrets: inherit` a todos los trabajos; rechazar `pull_request_target`, claves entre comillas y pasos en línea. Un caso en `check-signing-key.test.mjs` y en `scripts/fixtures/` por cada forma.
- Confianza: alta

### NET-5 · baja · funcionamiento
**Un corte de luz durante el cambio de ejecutables deja la portable sin programa principal**
- Dónde: `src-tauri/src/portable_update.rs:293-324, 256-261`
- Qué pasa: `swap` aparta primero los tres ejecutables y luego mete los nuevos. La vuelta atrás solo cubre errores dentro del mismo proceso, no que el proceso muera. Si ya se movió algún ejecutable nuevo, el arranque siguiente ve `update\` incompleta y la descarta sin restaurar los `.old`.
- Escenario: se va la luz entre el primer cambio de nombre y el cuarto: no existe `Spacewise.exe`, solo `Spacewise.exe.old`. La ventana es de milisegundos, pero la persona no tiene ninguna pista para recuperarla.
- Arreglo propuesto: cambiar los ejecutables de uno en uno, con `Spacewise.exe` el último, y al arrancar completar o deshacer un cambio a medias antes de descartar `update\`. Prueba con `MemFs` que pare tras cada cambio de nombre y compruebe el arranque siguiente.
- Confianza: alta

### NET-6 · media · funcionamiento
**Instalar una actualización puede cerrar la app a mitad de una limpieza**
- Dónde: `src-tauri/src/updater_ipc.rs:157-204, 365-385`; `tauri-plugin-updater` 2.14.1 `updater.rs:1050` (`std::process::exit(0)`); la comprobación que falta ya existe en `src-tauri/src/ipc/clean.rs:550-559` (`is_busy`)
- Qué pasa: `install_update` no mira si hay una limpieza ni toma su bloqueo. Al acabar la descarga, el plugin lanza el instalador y termina el proceso sin esperar a nadie. El instalador solo espera al CLI (`hooks.nsh:19-26`), no a la app ni al ayudante elevado.
- Escenario: la persona acepta la actualización; como la descarga no se ve (NET-2), sigue trabajando y lanza una limpieza. La descarga termina y la app se cierra con la limpieza a medias: sin resultado en pantalla y con el registro de la operación incompleto (el arranque siguiente solo anota «mutex_abandoned»).
- Arreglo propuesto: rechazar con `Busy` antes del diálogo si `is_busy`, y separar `download` de `install` para tomar el bloqueo de limpieza justo antes de instalar (o esperar a que quede libre). Prueba: con el bloqueo tomado, `install_impl` devuelve `Busy` y no instala.
- Confianza: alta en la falta de comprobación; no se reprodujo en la app

### NET-7 · media · seguridad
**La casilla de borrar datos del desinstalador deja los análisis y el historial**
- Dónde: `src-tauri/nsis/installer.nsi:635-651`; `src-tauri/src/data_dir.rs:3-5, 59-69`
- Qué pasa: la casilla borra `%APPDATA%\io.github.spacewise.app` y `%LOCALAPPDATA%\io.github.spacewise.app` (el perfil de WebView2). Los datos de verdad (ajustes, historial, registro y análisis con nombres de archivos, incluso de otras cuentas si se analizó como administrador) están en `%LOCALAPPDATA%\Spacewise`, que no se toca.
- Escenario: alguien desinstala marcando la casilla antes de ceder el equipo; la lista de nombres de sus archivos sigue en el disco.
- Arreglo propuesto: con la casilla marcada y fuera del modo actualización, borrar también `%LOCALAPPDATA%\Spacewise` sin seguir enlaces, mejor con una orden del CLI que reutilice «Borrar datos locales» y se llame antes de borrar el CLI. Prueba: instalar, crear datos, desinstalar con `/DELETEAPPDATA` y comprobar que la carpeta no queda.
- Confianza: alta por lectura; no se ejecutó el desinstalador

## Dudas (sin confirmar)
- Si la actualización coincide con `spacewise-helper.exe` trabajando, el instalador no podría reemplazarlo y mostraría un aviso de Windows de archivo en uso. No se probó.
- `gh release create` no marca las versiones previas (`v1.0.0-rc.1`) como tales: pasarían a ser la última y se ofrecerían a todos. No consta que se vayan a publicar.

## Lo que está bien (máximo 5 líneas)
- La clave del actualizador solo está en un trabajo limpio, con el firmador fijado por SHA-256, y las firmas se verifican antes de publicar.
- El zip portable solo entrega tres nombres fijos, con tope de tamaño y firma comprobada dos veces.
- Los informes llevan una lista cerrada de campos, revisan el permiso justo antes de enviar y tienen cola y reintentos acotados.
- Todas las acciones están fijadas por SHA, sin cachés compartidas ni `pull_request_target`; `deny.toml` no ignora ningún aviso.

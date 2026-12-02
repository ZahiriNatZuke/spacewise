# Qué dicen los usuarios de las apps de análisis y limpieza de disco

Fecha: 2026-12-02. Investigación de solo lectura. Reddit bloquea la lectura directa de páginas, así que de los hilos de Reddit solo tengo el extracto que devuelve el buscador (marcado «extracto»). Lo demás se leyó en la página. Lo marcado «no verificado» viene de resultados de búsqueda sin abrir la fuente.

## 1. Quejas recurrentes por tema

### 1.1 Lentitud en el escaneo
- WinDirStat clásico tarda mucho más que WizTree porque recorre carpeta por carpeta, mientras WizTree lee la MFT de NTFS. En Hacker News (WinDirStat): uno cuenta unos 30 s contra unos 3 s de WizTree; otro habla de «50 veces más rápido». https://news.ycombinator.com/item?id=40449767
- Matiz: desde WinDirStat 2.0.1 (oct. 2024) hay quien dice que ya es tan rápido como WizTree (anécdota, no medición) y el proyecto activo mejoró mucho el tiempo. https://alternativeto.net/software/windirstat/about/
- WizTree también tiene su pega: en carpetas o en recursos de red SMB no puede leer la MFT y va mucho más lento (comentario de `jasode` en el mismo hilo HN). Además no muestra nada hasta terminar, mientras TreeSize Free muestra resultados enseguida (AlternativeTo, ver búsqueda de WizTree vs TreeSize). https://alternativeto.net/software/wiztree/
- Lección útil de los sysadmins: aceptan esperar «uno o dos minutos» si la representación gráfica es mejor (SpaceSniffer). https://www.reddit.com/r/sysadmin/comments/6x43dr/wiztree_3_has_just_been_released_its_an_amazingly/ (extracto)

### 1.2 Tamaños que no cuadran
- Enlaces duros (hardlinks): WinSxS parece enorme en Explorador y en herramientas que cuentan cada enlace. WinDirStat y WizTree los cuentan doble (HN, `useless_foghorn`). Hay incidencias abiertas en WinDirStat para mostrar el espacio compartido: https://github.com/windirstat/windirstat/issues/340 y https://github.com/windirstat/windirstat/issues/108
- Un usuario nuevo en r/WinDirStat pregunta cómo «limpiar» hardlinks y le responden que borrarlos rompería Windows. https://www.reddit.com/r/WinDirStat/comments/1rsvo7r/how_do_i_clean_up_these_hard_links_i_have_never/ (extracto)
- Archivos en la nube (OneDrive/Dropbox/Google Drive): WinDirStat marcó una unidad al 140 % por contar los marcadores de posición (`CJefferson`); con Google Drive, el cliente descarga todo antes de que WinDirStat lo lea (`xd1936`). WizTree sí reconoce los archivos en la nube como «sin espacio local» (HN, mismo hilo). Con Mac pasa igual: `ncdu` sobre la carpeta personal dispara descargas de iCloud (`LeoPanthera`).
- WizTree mostrando 30 GB para BlueStacks que «Windows no confirma». https://www.reddit.com/r/software/comments/1aozjly/looking_for_a_software_that_tells_me_disk_space/ (extracto)
- Sin ser administrador faltan datos (carpetas de otros usuarios en servidores, `convFixb`); en r/sysadmin preguntan si hay que correrlo como servicio para ver todo.

### 1.3 Borrados que rompieron cosas
Ver sección 3, con incidentes concretos.

### 1.4 El escándalo de CCleaner (malware, telemetría, empaquetado)
- Septiembre de 2017: el instalador oficial 5.33 (y CCleaner Cloud 1.07) salió con una puerta trasera de dos etapas, firmado con el certificado válido de Piriform; unos 2,27 millones de equipos. Declaración del propio Avast: https://blog.avast.com/update-to-the-ccleaner-5.33.6162-security-incident ; resumen técnico: https://www.pcworld.com/article/3225407/ccleaner-downloads-infected-malware.html
- Agosto-septiembre de 2018, versión 5.45 con «Active Monitoring»: telemetría a servidores de Avast, sin forma de apagarla en la versión gratuita; se volvía a activar al reiniciar o reabrir; el programa no se cerraba del todo; actualizaciones automáticas forzadas. https://www.ghacks.net/2018/09/19/new-ccleaner-scandal-forced-automatic-updates/ ; hilos (extractos): https://www.reddit.com/r/software/comments/93rnfn/dont_install_or_upgrade_to_ccleaner_545/ , https://www.reddit.com/r/technology/comments/940jbk/ccleaner_provokes_fury_over_active_monitoring/ , https://www.reddit.com/r/windows/comments/9749nw/why_you_should_stop_using_ccleaner_on_windows/
- Empaquetado: el instalador mete Avast Antivirus «otra vez» (2019). https://www.reddit.com/r/privacy/comments/b4grqq/ccleaner_installer_is_sneaking_in_avast_again/ (extracto). Los usuarios migran a BleachBit, PrivaZer y Wise Disk Cleaner.
- Patrón que se repite en los comentarios: «usa el limpiador una vez y desinstálalo»; la confianza no se recupera tras un incidente.

### 1.5 Limpiadores de registro
- Microsoft no respalda ni garantiza los limpiadores de registro; recomienda Restaurar sistema y el Liberador de espacio. https://support.microsoft.com/kb/2563254
- Caso en el foro de CCleaner: tras el limpiador de registro dejaron de funcionar audio, búsqueda de Windows y menú Inicio; un moderador del propio foro dice que Windows 10/11 cambia tanto el registro que ningún limpiador es seguro. https://community.ccleaner.com/t/broke-basic-pc-functions/78032
- Las fuentes coinciden en que la ganancia de rendimiento es nula o casi nula (unos KB).
- Matiz honesto: hay quien dice llevar años sin problemas; el riesgo es de cola, no frecuente.

### 1.6 Falsos positivos de antivirus
- WizTree 4.17: el instalador marcado «objeto sospechoso» por ESET NOD32. https://forum.eset.com/topic/39661-false-positive-wiztree-417-installer/
- Causa estructural: estas apps leen la MFT en bruto, piden administrador y borran masivamente, lo que se parece a malware. Descargar siempre del sitio oficial y firmar el binario es la mitigación.
- Efecto inverso: copias falsas de CleanMyMac distribuyen ladrones de información. https://cybernews.com/security/fake-cleanmymac-website-delivers-macos-malware/

### 1.7 Interfaz fea, confusa o intimidante
- WinDirStat: «no tiene ni capturas»; UI criticada (`swozey`); WizTree tampoco enseña capturas en su web (`tyleo`). HN https://news.ycombinator.com/item?id=40449767
- En DaisyDisk, el mayor reproche de usuarios no técnicos es el miedo: ven carpetas del sistema y no saben qué se puede borrar («confusión y ansiedad»). https://diskcompanion.com/blog/daisydisk-review-is-it-worth-it/ (reseña de un competidor, tomar con cautela)
- WinDirStat clásico: no se actualiza durante el escaneo, solo muestra el resultado al final; SpaceSniffer sí muestra en vivo y gusta (`smusamashah`, `Sakos`).

### 1.8 «No permite borrar» o «borra sin preguntar»
- Czkawka CLI borra duplicados sin pedir confirmación ni avisar en la ayuda. Issue #46 titulado «EXTREMELY DANGEROUS». https://github.com/qarmin/czkawka/issues/46
- Czkawka: la opción de mandar a la papelera viene desmarcada por defecto (guías), y el borrado directo es irreversible. https://www.linuxreviews.org/Find_And_Remove_Duplicate_Files,_Similar_Images_And_More_With_Czkawka
- DaisyDisk se elogia por no esconder el borrado tras un muro de pago; WizTree y WinDirStat borran, pero sin reglas de seguridad.
- CCleaner/Mac: reseñas de «scareware» describen contadores falsos de infecciones, borrado sin revisión y suscripción obligatoria. https://cleanwithcrumb.com/blog/are-mac-cleaner-apps-safe/ (fuente de un competidor)

### 1.9 Consumo de memoria
- WizTree sube mucho de RAM en discos grandes frente a TreeSize Free (AlternativeTo, ver 1.1).
- SpaceSniffer: cuelgues y alto consumo en discos grandes (`jonathanlydall`, HN).
- `windirstat-next` (reescritura) se anuncia justamente por escanear más rápido y gastar menos memoria (`molticrystal`, HN).
- Everything tarda 30-60 s en indexar al arrancar (`LelouBil`); se sugiere correrlo como servicio.

### 1.10 OneDrive y nube
- OneDrive borrando archivos solos o al borrar la carpeta local (el cambio se sincroniza a la nube): un usuario perdió 47 GB. https://learn.microsoft.com/en-us/answers/questions/5821013/why-is-onedrive-deleting-some-of-my-files y https://learn.microsoft.com/en-us/answers/questions/5787282/onedrive-spontaneously-deletes-contents-of-folder(
- Storage Sense: la regla de Descargas solo actúa en la raíz, no en subcarpetas (confirmación de Microsoft), y hubo quejas de que vació la papelera tras 30 días al activarlo. https://learn.microsoft.com/en-us/answers/questions/2185206/does-storage-sense-deletion-works-for-nested-folde ; https://techcommunity.microsoft.com/blog/filecab/windows-10-and-storage-sense/428270
- Un limpiador que toque archivos «solo en la nube» puede forzar descargas masivas o borrar de la nube.

### 1.11 Suscripción y licencias
- TreeSize (JAM Software) pasó la edición Professional a solo suscripción y dejó sin soporte las licencias perpetuas que no migren (julio de 2026). Reddit: «una herramienta así debería ser de código abierto, pero desde luego no por suscripción» (extracto). https://www.reddit.com/r/pcmasterrace/comments/1uxx9mj/another_perpetual_license_being_discontinued_and/ ; noticia: https://arstechnica.com/gadgets/2026/07/treesize-wont-renew-perpetual-license-support-unless-users-subscribe/ ; https://consumerrights.wiki/w/TreeSize
- WizTree: la versión 3.38 fue la última gratuita para uso comercial; pide donaciones con frecuencia (HN, `password4321`, `Jackson__`).
- CleanMyMac: cobros tras cancelar la prueba y «Lifetime» discutido. https://www.reddit.com/r/MacOS/comments/1b9t5h3/cleanmymacx_is_a_scam/ (extracto); https://www.reddit.com/r/mac/comments/1h3rpfv/beware_of_macpaws_lifetime_scam_with_cleanmymac/ (extracto)
- Código cerrado y donationware despiertan desconfianza frente a WinDirStat (GPL). Ver también el debate de licencia de «FastWinDirStat» (HN).

### 1.12 Otras
- Telemetría y recogida de datos de MacPaw se discute (extracto): https://www.reddit.com/r/mac/comments/1iet32h/is_it_normal_for_macpaw_to_collect_all_of_these/
- BleachBit: errores en Firefox/Chrome («acceso denegado», tablas SQLite), perfiles en otra unidad no reconocidos. https://github.com/bleachbit/bleachbit/issues/2152 , https://github.com/bleachbit/bleachbit/issues/2052
- Czkawka GTK dejó de mantenerse; se migra a Krokiet. https://github.com/qarmin/czkawka/releases

## 2. Elogios y funciones más pedidas

### Elogios
- Velocidad extrema leyendo la MFT: WizTree («la mejor herramienta de tamaños en Windows en 21 años», `barfbagginus`; sin dudas antes de actuar). https://news.ycombinator.com/item?id=40449767 ; reseña: https://www.pcworld.com/article/2036835/review-find-out-whats-taking-up-space-on-your-drive-in-seconds-with-wiztree.html
- Portabilidad y ausencia de hostilidad de WinDirStat: un binario pequeño, sin popups ni telemetría, funciona en casi cualquier Windows (`accrual`, `userbinator`). HN, mismo hilo.
- Visualización viva y que respeta NTFS en SpaceSniffer: compresión, junctions, flujos alternativos (`worewood`).
- DaisyDisk: rapidez (unos 14-24 s para 100-200 GB en reseñas), mapa de anillos claro, animación al bajar de nivel, borrado sin muro de pago ni renovaciones. https://apps.apple.com/us/app/daisydisk/id411643860?mt=12&see-all=reviews&platform=mac ; https://cyberlab.com/daisydisk-review/ ; https://news.ycombinator.com/item?id=13575179 ; HN id=40449767 (su diseñador original comenta que los treemaps casi no han avanzado en algoritmos).
- TreeSize Free: elogiado por la versión gratuita y por mostrar resultados mientras escanea (HN).
- CleanMyMac: lo que gusta es el desinstalador que quita restos y el actualizador (extracto). https://www.reddit.com/r/MacOS/comments/112oyez/cleanmymac_xwhy_so_many_mixed_reviews/

### Funciones más pedidas
- Contar bien los enlaces duros y mostrar «espacio compartido» (WinDirStat #340, #108).
- Tratar archivos de la nube como «sin espacio local» y poder escanear sin hidratarlos (HN: CJefferson, xd1936).
- Mostrar resultados mientras escanea y que no se congele (WizTree, WinDirStat, SpaceSniffer).
- Rapidez también en redes/SMB y carpetas sueltas (HN: jasode; WizTree añadió «leer toda la MFT al elegir carpeta» en 4.20).
- Poder escanear como administrador/servicio para ver otros usuarios sin pedir privilegios a cada paso.
- Mover a la papelera por defecto, confirmar, y reemplazar duplicados por enlaces en vez de borrar (Czkawka #1408, #80).
- Capturas y una web que enseñe la interfaz antes de instalar (HN).
- Tipo GNOME Baobab para Windows (AlternativeTo, comentario en WinDirStat).
- DaisyDisk en G2: que escanee al arrancar (G2). https://www.g2.com/products/daisydisk/reviews

## 3. Incidentes reales de borrado o sistema roto

1. **BleachBit y el perfil de usuario (2026, r/datarecovery).** Un escaneo borró 173 GB, casi todo clasificado como «Papelera de reciclaje» aunque ésta tenía pocos archivos; después falló el servicio de perfiles de usuario. Recuperó los datos arrancando desde USB. Lección: la vista previa no coincidió con lo borrado; hay que verificar lo que se va a borrar justo antes y contra lo mostrado. https://www.reddit.com/r/datarecovery/comments/1qvljw7/critical_issue_after_using_bleachbit_user_profile/ (extracto, no pude abrir el hilo)
2. **BleachBit borra Escritorio sin salir en la vista previa (issue #1702, v4.6.0).** El responsable no logró reproducirlo durante meses; en febrero de 2026 halló la causa probable: al vaciar la papelera seguía junctions y enlaces simbólicos. Corregido («no seguir junctions/symlinks en la papelera»), cerrado el 13-feb-2026. Lección: nunca seguir junctions ni symlinks al borrar; usar la lista exacta de la vista previa. https://github.com/bleachbit/bleachbit/issues/1702
3. **Czkawka sustituye por enlaces y en su lugar borra (issues #1498, #1188).** En Windows sin permisos de administrador la creación del enlace fallaba, y los duplicados se perdían; el registro decía «no se pudo borrar» aunque sí se borró. Un usuario tuvo que rehacer miles. Lección: verificar el resultado real de cada operación, crear el enlace antes de borrar y revertir si falla. https://github.com/qarmin/czkawka/issues/1498 ; https://github.com/qarmin/czkawka/issues/1188
4. **Czkawka CLI borra sin avisar (issue #46).** Lección: cero acciones destructivas por defecto; modo simulación obligatorio. https://github.com/qarmin/czkawka/issues/46
5. **Windows 10 1809 y la carpeta Documentos (oct. 2018).** El programa de actualización «quitó duplicados» de carpetas conocidas que habían sido redirigidas y borró la carpeta que aún contenía los datos; Microsoft retiró la actualización. Lección: nunca tratar una carpeta como duplicado sin comprobar su contenido y que el destino sea el de verdad. https://blogs.windows.com/windowsexperience/2018/10/09/updated-version-of-windows-10-october-2018-update-released-to-windows-insiders/ ; https://www.ghacks.net/2018/10/10/microsoft-fixed-the-data-loss-issue-in-windows-10-version-1809/
6. **Liberador de espacio: casilla «Descargas» (1809).** Microsoft añadió la carpeta Descargas como categoría de limpieza; usuarios borraron sin querer sus archivos. Lección: las carpetas personales no son «basura» ni aunque estén en una lista; etiqueta con riesgo y confirmación separada. https://www.techradar.com/news/windows-10-october-2018-updates-disk-cleanup-could-delete-the-contents-of-your-downloads-folder ; https://www.ghacks.net/2018/10/09/windows-10-version-1809-pay-attention-to-disk-cleanup-settings/
7. **CleanMyMac y archivos de otras apps (foros Mac).** DEVONthink: borró `Inbox.dtBase2` tratándolo como «restos» (la función es solo para apps ya desinstaladas); otros hablan de bibliotecas de Fotos dañadas, correo borrado y ajustes perdidos. Casos anecdóticos y de años distintos. Lección: archivos de usuario dentro de carpetas de aplicaciones no son restos; no adivinar por nombre. https://discourse.devontechnologies.com/t/anyone-have-problems-with-cleanmymac-new-version/82317 ; https://forums.macrumors.com/threads/cleanmymac-deleted-system-files.989155/ ; https://discussions.apple.com/thread/255526751
8. **Limpiador de registro de CCleaner (foro oficial).** Audio, búsqueda y menú Inicio dejaron de funcionar. Lección: no incluir limpieza de registro; si se incluyera, copia de seguridad restaurable. https://community.ccleaner.com/t/broke-basic-pc-functions/78032
9. **Borrar la carpeta OneDrive local (Microsoft Q&A).** 47 GB perdidos; el borrado se sincronizó a la nube y no pasó por la Papelera local. Lección: detectar carpetas sincronizadas y avisar de que borrar es borrar en la nube. https://learn.microsoft.com/en-us/answers/questions/5821013/why-is-onedrive-deleting-some-of-my-files
10. **CCleaner 5.33 comprometido (2017).** Puerta trasera en el instalador firmado. Lección: cadena de suministro; firmar, publicar sumas, builds reproducibles, actualizaciones verificadas. https://blog.avast.com/update-to-the-ccleaner-5.33.6162-security-incident

## Lecciones para nuestra app (priorizadas)

1. **Nada se borra de forma definitiva por defecto.** Siempre a la Papelera (o a una cuarentena propia con deshacer durante N días) y confirmación con el recuento y el tamaño exactos. Fuentes: Czkawka #46, #1498; BleachBit.
2. **La vista previa es el contrato.** Lo que se borra es exactamente la lista mostrada, recalculada justo antes de ejecutar; se aborta si algo cambió. No seguir junctions, symlinks ni puntos de reanálisis al borrar (BleachBit #1702 y el caso de los 173 GB).
3. **Verificar cada operación y revertir si falla.** Crear el enlace antes de borrar el duplicado; no fiarse de códigos de retorno sin comprobar el estado real (Czkawka #1498).
4. **Cuatro niveles de riesgo en la interfaz**: seguro (temporales, caché), revisar (Descargas, instaladores), peligroso/ no tocar (sistema, WinSxS, registro) y bloqueado. Las carpetas personales y las sincronizadas con la nube nunca entran en «limpieza inteligente» (Descargas 1809, DEVONthink).
5. **No tocar el registro ni WinSxS a mano.** Para WinSxS usar solo DISM/limpieza oficial y mostrar el tamaño real, no el de Explorador (Microsoft KB, foro de CCleaner, WinDirStat #340).
6. **Tamaños correctos**: contar enlaces duros una vez, mostrar «espacio compartido», distinguir tamaño lógico y en disco, y archivos de nube como «solo en la nube» sin descargarlos ni contarlos (HN, WinDirStat #108/#340).
7. **Velocidad al estilo WizTree con MFT/USN en NTFS** (con elevación opcional, clara y justificada), alternativa más lenta pero válida sin administrador, y resultados progresivos mientras escanea. Aceptable tardar si se ve avanzar (SpaceSniffer).
8. **Visualización clara al estilo DaisyDisk**: mapa de anillos o treemap fluido con animación de bajada, capturas en la web y una explicación de cada elemento en lenguaje llano, para que el miedo a «¿puedo borrar esto?» no frene al usuario. Mostrar «para qué sirve» junto a cada carpeta del sistema.
9. **Confianza y privacidad**: sin telemetría por defecto, ni bundling, ni apagado que se reactive, ni cierre falso; todo lo que se envíe, opt-in y documentado. Código abierto si es posible; sin anuncios ni popups (lecciones CCleaner 2018 y 2019; elogios a WinDirStat).
10. **Seguridad de la cadena de suministro**: instalador y binarios firmados, sumas publicadas, builds reproducibles, actualizaciones firmadas y manuales o con aviso; plan para falsos positivos (enviar muestras a los antivirus en cada versión; WizTree 4.17/ESET) y aviso contra copias falsas (CleanMyMac falso).
11. **Modelo de licencia previsible**: escaneo, análisis y borrado manual gratis y sin muros; si hay de pago, perpetua o claramente anunciada, nunca quitar lo ya comprado (TreeSize 2026, CleanMyMac, WizTree). Cancelación sencilla.
12. **Modo simulación y registro exportable** de todo lo hecho; y un informe «qué se hizo y cómo deshacerlo». Punto de restauración opcional antes de limpiezas de sistema.
13. **Rendimiento de memoria**: escaneo por streaming con estructuras compactas, límites claros y poca RAM en discos de millones de archivos (WizTree, SpaceSniffer, objetivo de windirstat-next).
14. **Extras pedidos**: duplicados con reemplazo por enlace (con las salvaguardas de la lección 3), ver otros usuarios sin pedir privilegios a cada paso, escaneo de recursos de red, ejecutar al arrancar si el usuario quiere (G2).

### Limitaciones de esta investigación
- Reddit no se pudo abrir directamente; los hilos de Reddit y el de BleachBit de 173 GB se citan por extractos del buscador.
- No se consultaron temas largos de HN o GitHub más allá de los enlazados; los incidentes de CleanMyMac son anécdotas de foros, sin cuantificar frecuencia.
- No hubo búsqueda específica de SpaceSniffer (abandono) ni de issues de WizTree, que no es de código abierto; el estado del proyecto SpaceSniffer queda sin verificar.

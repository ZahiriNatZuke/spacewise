# Hallazgos: ejecución y verificación de herramientas externas

Revisado: `crates/cleaner/src/command.rs`, `child_env.rs`, `pnpm_store.rs`, `live.rs`, `verify/` (menos `reason.rs`), `ffi/process.rs`, `ffi/trust.rs`, `ffi/acl.rs`, `ffi/final_path.rs`, `build.rs`, `build_support/`, `scripts/known-tools/`. No revisado: `verify/reason.rs` y el resto de `ffi/` (mutex, papelera, registro), que no lanzan ni verifican herramientas. No se ejecutó nada: todo es lectura.

## Hallazgos

### TOOLS-1 · media · seguridad
**De `pnpm.exe` solo se verifica el ejecutable, no la carpeta `dist` que lo acompaña**
- Dónde: `crates/cleaner/src/verify/mod.rs:196-248` (`decide_by_hash`), `:433-492` (sin comprobación de paquete para `LaunchForm::Exe`, y el hash aprobado es solo el del `.exe`); `crates/cleaner/src/verify/publishers.rs:35`
- Qué pasa: la tabla guarda el paquete entero de `pnpm-standalone` (456 ficheros en 11.29.0, entre ellos `dist/pnpm.mjs` y `dist/worker.js`), pero el verificador solo compara `pnpm.exe`. Nada comprueba ni retiene los demás ficheros, y no hay segunda pasada al terminar.
- Escenario: pnpm 11 autónomo en una carpeta que la persona puede escribir, al limpiar `%LOCALAPPDATA%\pnpm-cache` (que no exige conocer la versión) o un almacén `v11` si hay un `package.json` junto al `.exe`. Sale «versión desconocida» y ella lo aprueba. Después cambia `dist\pnpm.mjs`: el hash del `.exe` es el mismo, la aprobación sigue valiendo y Spacewise lo lanza. Con el pnpm de npm, el mismo cambio sí se detecta.
- Arreglo propuesto: comparar la carpeta de `pnpm.exe` con la lista de su versión, retener los ficheros, meter su lista en el hash aprobado y repetir la pasada al final. Prueba: `pnpm.exe` conocido con un `dist/pnpm.mjs` cambiado no sale verificado y pierde la aprobación.
- Contraste: REQ-074 manda tratar el `.exe` autónomo solo por su hash, y el modelo de amenazas no lista `dist` como riesgo residual. Las pruebas de `verify.rs` cubren un `dist` cambiado solo en el pnpm de corepack (línea 984). En pnpm 12 la tabla no trae `dist/pnpm.mjs`.
- Confianza: media (falta comprobar en una instalación real que el `.exe` de pnpm 11 carga `dist/pnpm.mjs`)

### TOOLS-2 · baja · rendimiento
**Cada verificación de un paquete copia la tabla entera de hashes**
- Dónde: `crates/cleaner/src/verify/mod.rs:509-512`
- Qué pasa: `self.table.clone()` copia los mapas de todas las herramientas y versiones (36 863 rutas, 1,5 MB solo de texto), también en la vista previa, donde la segunda pasada nunca se ejecuta.
- Escenario: cada vista previa y cada lanzamiento de npm, pnpm, yarn o pip hace decenas de miles de reservas de memoria que se tiran enseguida. No está medido.
- Arreglo propuesto: guardar la tabla tras un `Arc`, o pasar a la segunda pasada solo las versiones de esa herramienta. Las pruebas de `verify.rs` ya cubren el comportamiento.
- Confianza: alta en la copia, sin medir el tiempo

### TOOLS-3 · baja · funcionamiento
**«Detener» durante la verificación no evita que la herramienta arranque**
- Dónde: `crates/cleaner/src/command.rs:994-1050`, `crates/cleaner/src/ffi/process.rs:407-464`; la última consulta previa está en `crates/cleaner/src/engine.rs:364`
- Qué pasa: el aviso de parada se mira antes de empezar el elemento y luego solo con el proceso ya en marcha, tras una primera espera de 200 ms. Entre medias se calculan los hashes del paquete completo (unos 2000 ficheros en npm) sin mirarlo.
- Escenario: la persona pulsa «Detener» mientras se verifica npm. `npm cache clean --force` arranca igual y puede borrar durante unos 200 ms antes de que lo corten.
- Arreglo propuesto: consultar `cancel` justo antes de `launch` y devolver `CommandError::Cancelled`. Prueba: un verificador doble que cancela dentro de `verify`, y comprobar que el proceso falso nunca arrancó. La prueba actual (`tests/command.rs:730`) solo cancela con el proceso en marcha.
- Confianza: alta

### TOOLS-4 · baja · funcionamiento
**Elegir solo `pnpm-cache` también limpia el almacén por defecto de pnpm, sin nombrarlo ni comprobarlo**
- Dónde: `crates/cleaner/src/pnpm_store.rs:59-66`, `crates/cleaner/src/command.rs:948-951` y `:1021-1024`; `docs/rules/disk-rules-seed.json` (regla `pnpm-store-prune`)
- Qué pasa: para `%LOCALAPPDATA%\pnpm-cache` se lanza `pnpm store prune` sin `--store-dir`, así que pnpm elige el almacén. Tampoco se aplican la comprobación de enlaces ni la retención de carpetas (F5-27).
- Escenario: la persona marca solo `pnpm-cache` y deja sin marcar el almacén. pnpm quita también los paquetes sin uso de su almacén por defecto, que la vista previa no enseñó como elegido.
- Arreglo propuesto: tratar `pnpm-cache` como carpeta normal, o pasar siempre el almacén y decirlo en la vista previa. La prueba `only_the_pnpm_rule_gets_the_store` fija hoy el comportamiento actual y habría que cambiarla.
- Confianza: alta en los argumentos que se pasan; el efecto sale de lo que hace `pnpm store prune`, no se ejecutó

## Dudas (sin confirmar)
- El zip oficial de `pnpm.exe` no trae `package.json`, así que `package_major` no sabe su versión y no limpia ningún almacén, aunque la tabla la sabría por el hash. Además `resolve` se queda con ese `.exe` y no prueba un pnpm de npm que sí serviría (solo busca en corepack). La 0.3.1 aceptó lo primero (`verification.md:48`).
- pnpm 12 está en la tabla, pero `reads` no lo empareja con ningún almacén. Falta saber qué formato usa.
- Cada candidato de la vista previa vuelve a verificar su herramienta desde cero (`src-tauri/src/ipc/clean.rs:690`), así que varios almacenes repiten todos los hashes. Falta medir si se nota.
- Un `uv.toml` o `NuGet.Config` en una carpeta superior puede mover lo que se limpia: ya está aceptado como riesgo residual 1.

## Lo que está bien (máximo 5 líneas)
- Lanzamiento sin shell, proceso suspendido hasta entrar en su Job, herencia limitada a tres handles y tuberías que se vacían aunque se pase el tope.
- La firma exige un editor concreto y se comprueba sobre el mismo handle que se retiene hasta el final.
- La salida en vivo tiene tope de líneas y quita secuencias de control.

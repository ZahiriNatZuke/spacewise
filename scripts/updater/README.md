# Clave de firma del updater (REQ-046, REQ-058)

Los paquetes de actualizacion se firman con una clave de Tauri. La **publica** va en la
configuracion de la app; la **privada** nunca esta en el repo.

## Generarla (una sola vez)

```powershell
pwsh -File scripts/updater/generate-key.ps1
```

El script:

1. genera el par con `pnpm tauri signer generate` en una carpeta temporal nueva;
2. cifra la privada y su contrasena (aleatoria) con DPAPI de usuario en
   `~\.claude\secrets\_shared\TAURI_SIGNING_PRIVATE_KEY.dpapi` y
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD.dpapi`, sin imprimirlas;
3. borra la carpeta temporal y muestra solo la clave publica.

Se niega a sobrescribir una clave existente: rotarla deja sin actualizacion a las instalaciones
que ya tienen la clave anterior.

## Despues de generarla

1. Pegar la clave publica en `plugins.updater.pubkey` de `src-tauri/tauri.conf.json`, junto con
   `plugins.updater.endpoints` (el endpoint fijo de `src-tauri/src/updater.rs`, `ENDPOINT`).
2. En CI, guardar la privada y la contrasena como secretos cifrados del repo
   (`TAURI_SIGNING_PRIVATE_KEY` y `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Subirlos con `gh secret set`
   leyendo el valor desde el `.dpapi` en el mismo proceso, sin imprimirlo ni ponerlo en la linea de
   comandos.
3. Para firmar en local, pasar las dos variables al proceso de build con el lanzador de secretos
   (`mcp-secret-exec.ps1`); nunca como variable permanente.
4. Comprobar que ningun fichero versionado contiene la clave privada (Gitleaks, REQ-058).

## Comprobacion manual de REQ-046

Servir en local una actualizacion con un byte cambiado en el paquete y comprobar que la app la
rechaza sin instalarla.

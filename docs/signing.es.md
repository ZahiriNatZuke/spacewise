# Firma de Spacewise

> Versión en inglés: [signing.en.md](signing.en.md). Las dos dicen lo mismo.

Esta página explica cómo se firman los binarios de Spacewise, cómo comprobar una descarga y qué pasa mientras no
haya firma de pago.

## Estado actual

- **Firma de actualizaciones (minisign): sí.** Cada paquete que el actualizador descarga va firmado con una
  clave privada que solo tiene el proyecto. La clave pública está en `src-tauri/tauri.conf.json`
  (`plugins.updater.pubkey`). La app rechaza cualquier paquete que no cuadre con esa clave.
- **Firma Authenticode (el certificado que Windows comprueba): no, de momento.** El proyecto arranca con la opción
  gratuita. Las versiones publicadas así no llevan firma Authenticode de producción, y sus notas de versión lo dicen.
  Windows SmartScreen puede mostrar un aviso al ejecutar el instalador. Es normal con una firma sin pagar.
- La solicitud de firma gratuita para proyectos de código abierto (SignPath Foundation) es una opción que sigue
  pendiente de valorar.

Esta decisión se puede cambiar. Si se decide pagar un certificado (Azure Artifact Signing), la configuración ya está
preparada, como se describe abajo.

## Cómo se firma el instalador

El script `scripts/signing/sign.ps1` lo llama Tauri (`signCommand` en `src-tauri/tauri.conf.json`) para cada binario
que se empaqueta. Lee todo de variables de entorno, así que **no hay credenciales en el repositorio**.

La variable `SPACEWISE_SIGN_MODE` decide qué hace:

| Modo | Qué hace | Cuándo se usa |
|---|---|---|
| `none` (por defecto) | No firma; deja el fichero sin firma Authenticode | Versiones publicadas hoy |
| `test` | Firma con un certificado de prueba del almacén del usuario (`SPACEWISE_TEST_CERT_THUMBPRINT`) | Solo en tu equipo, para probar. Nunca en CI ni en una release |
| `azure` | Firma con Azure Artifact Signing (`SPACEWISE_AZURE_DLIB` y `SPACEWISE_AZURE_METADATA`, con la autenticación habitual de Azure) | Solo si se decide pagar el servicio |

El zip portable se arma con `scripts/release/package-portable.ps1`: `tauri build` solo firma una copia de `Spacewise.exe`, así que el script firma los dos `.exe` con el mismo `sign.ps1` y `scripts/release/check-signatures.ps1` hace fallar la release si su firma no coincide con la del instalador.

El certificado de prueba se crea con `scripts/signing/new-test-cert.ps1`. Un binario firmado con él no es de
confianza para nadie más: solo sirve para comprobar que la firma funciona.

## Cómo comprobar una descarga

Cada release publica:

- el instalador (`Spacewise_<versión>_x64-setup.exe`);
- el zip portable (`Spacewise-<versión>-portable-x64.zip`);
- un fichero `SHA256SUMS` con el hash de cada fichero publicado.

El instalador y el zip portable van cada uno con su firma minisign (`.sig`). El `SHA256SUMS` no va firmado.

Para comprobar el hash de tu descarga, en PowerShell:

```powershell
Get-FileHash -Algorithm SHA256 "C:\Users\user\Downloads\Spacewise_<versión>_x64-setup.exe"
```

Compara el resultado con la línea correspondiente de `SHA256SUMS`. Si no coincide, no ejecutes el fichero y repórtalo
como se explica en [SECURITY.es.md](../SECURITY.es.md).

Para ver si el instalador tiene firma Authenticode, en las propiedades del fichero, pestaña **Firmas digitales**.
Mientras la firma esté en `none`, esa pestaña no existirá.

Si Windows muestra un aviso de SmartScreen al abrir el instalador (con un texto como «Windows protegió tu PC»), pulsa
«Más información» y después «Ejecutar de todas formas». Las notas de cada versión están en la página de releases del
repositorio de GitHub, e indican que el instalador no lleva firma Authenticode de producción.

## Para quien mantiene el proyecto

- La clave privada de minisign va como secreto cifrado del repositorio de GitHub, nunca en el código ni en un log.
- Las acciones de GitHub Actions están fijadas por SHA, y los permisos de cada job son los mínimos necesarios
  (ver `.github/workflows/`).
- Al cambiar de la firma gratuita a la de pago, revisa esta página, las notas de versión y el modo de `sign.ps1`.

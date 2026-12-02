<#
.SYNOPSIS
  Genera la clave de firma del updater de Tauri (REQ-046, REQ-058). NO se ejecuta en CI.
.DESCRIPTION
  1. Genera el par con `tauri signer generate` en una carpeta temporal nueva.
  2. Cifra con DPAPI de usuario la clave privada y su contrasena (aleatoria) en
     ~\.claude\secrets\_shared\ como TAURI_SIGNING_PRIVATE_KEY.dpapi y
     TAURI_SIGNING_PRIVATE_KEY_PASSWORD.dpapi. Nada de esto se imprime.
  3. Borra la carpeta temporal y muestra SOLO la clave publica, para pegarla en `plugins.updater.pubkey`
     de src-tauri/tauri.conf.json.
  Se niega a sobrescribir una clave que ya exista (rotarla invalida las actualizaciones de las
  instalaciones actuales).
.EXAMPLE
  pwsh -File scripts/updater/generate-key.ps1
#>
[CmdletBinding()]
param(
    [string]$SecretsDir = (Join-Path $env:USERPROFILE '.claude\secrets\_shared')
)
$ErrorActionPreference = 'Stop'

$keyFile = Join-Path $SecretsDir 'TAURI_SIGNING_PRIVATE_KEY.dpapi'
$pwdFile = Join-Path $SecretsDir 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD.dpapi'
if ((Test-Path -LiteralPath $keyFile) -or (Test-Path -LiteralPath $pwdFile)) {
    throw "Ya existe una clave en $SecretsDir. No se sobrescribe; borrala a mano solo si de verdad quieres rotarla."
}
New-Item -ItemType Directory -Force -Path $SecretsDir | Out-Null

# Contrasena aleatoria de 32 bytes, solo en memoria.
$bytes = New-Object byte[] 32
[System.Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
$password = [Convert]::ToBase64String($bytes)

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("spacewise-updater-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $privatePath = Join-Path $tmp 'updater.key'
    # `tauri signer generate` no lee la contrasena del entorno: sin `-p` la pide por teclado y se queda
    # esperando. Va en `-p` desde una variable (nunca literal en el comando) y con `--ci` para no preguntar
    # nada. Queda visible unos instantes en la linea de comandos del proceso, solo para el mismo usuario.
    & pnpm tauri signer generate --ci -p $password --write-keys $privatePath --force 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "tauri signer generate fallo con codigo $LASTEXITCODE" }

    $private = (Get-Content -LiteralPath $privatePath -Raw).Trim()
    $public = (Get-Content -LiteralPath "$privatePath.pub" -Raw).Trim()
    if (-not $private -or -not $public) { throw 'La generacion no produjo las dos claves.' }

    ConvertTo-SecureString -String $private -AsPlainText -Force | ConvertFrom-SecureString |
        Set-Content -LiteralPath $keyFile -Encoding ascii
    ConvertTo-SecureString -String $password -AsPlainText -Force | ConvertFrom-SecureString |
        Set-Content -LiteralPath $pwdFile -Encoding ascii
}
finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    $password = $null
    $private = $null
}

Write-Host 'Clave privada y contrasena cifradas con DPAPI en:'
Write-Host "  $keyFile"
Write-Host "  $pwdFile"
Write-Host ''
Write-Host 'Clave PUBLICA (pegala en plugins.updater.pubkey de src-tauri/tauri.conf.json):'
Write-Host $public

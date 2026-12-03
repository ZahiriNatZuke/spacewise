<#
.SYNOPSIS
  Firma target\release\spacewise-cli.exe antes de `tauri build`, con el mismo sign.ps1 y SPACEWISE_SIGN_MODE.

.DESCRIPTION
  El instalador NSIS mete el CLI con `File` desde target\release: `tauri build` solo firma el exe
  principal, asi que el CLI iria sin firma. Este paso va entre `cargo build -p spacewise-cli --release`
  y `tauri build`. Con SPACEWISE_SIGN_MODE=none no firma nada (igual que el resto de exe).

.PARAMETER Release  Carpeta target\release (por defecto la del repo).
#>
[CmdletBinding()]
param([string]$Release)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Release) { $Release = Join-Path $repo 'target\release' }
$cli = Join-Path $Release 'spacewise-cli.exe'
if (-not (Test-Path $cli)) { throw "Falta $cli (cargo build -p spacewise-cli --release)" }
if ((Get-AuthenticodeSignature $cli).Status -eq 'NotSigned') {
  & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repo 'scripts\signing\sign.ps1') $cli
  if ($LASTEXITCODE -ne 0) { throw 'sign.ps1 fallo con spacewise-cli.exe' }
}
Write-Host "spacewise-cli.exe listo para empaquetar: $((Get-AuthenticodeSignature $cli).Status)"

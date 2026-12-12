<#
.SYNOPSIS
  Firma target\release\spacewise-cli.exe y spacewise-helper.exe antes de `tauri build`, con el mismo sign.ps1 y SPACEWISE_SIGN_MODE.

.DESCRIPTION
  El instalador NSIS mete el CLI y el ayudante elevado con `File` desde target\release: `tauri build` solo firma el exe
  principal, asi que irian sin firma. Este paso va entre `cargo build -p spacewise-cli -p spacewise-helper --release`
  y `tauri build`. Con SPACEWISE_SIGN_MODE=none no firma nada (igual que el resto de exe).

.PARAMETER Release  Carpeta target\release (por defecto la del repo).
#>
[CmdletBinding()]
param([string]$Release)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Release) { $Release = Join-Path $repo 'target\release' }
foreach ($name in 'spacewise-cli.exe', 'spacewise-helper.exe') {
  $exe = Join-Path $Release $name
  if (-not (Test-Path $exe)) { throw "Falta $exe (cargo build -p spacewise-cli -p spacewise-helper --release)" }
  if ((Get-AuthenticodeSignature $exe).Status -eq 'NotSigned') {
    & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repo 'scripts\signing\sign.ps1') $exe
    if ($LASTEXITCODE -ne 0) { throw "sign.ps1 fallo con $name" }
  }
  Write-Host "$name listo para empaquetar: $((Get-AuthenticodeSignature $exe).Status)"
}

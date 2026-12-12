<#
.SYNOPSIS
  Arma el zip portable (REQ-079) con Spacewise.exe, spacewise-cli.exe y spacewise-helper.exe firmados igual que el instalador.

.DESCRIPTION
  `tauri build` firma una COPIA de Spacewise.exe (la que parchea con el tipo de bundle NSIS y mete en
  el instalador); `target\release\Spacewise.exe` queda sin firma y con el tipo de bundle sin parchear
  (`__TAURI_BUNDLE_TYPE_VAR_UNK`), que es justo el que debe llevar la portable. Por eso este script
  firma explicitamente, con el mismo `sign.ps1` y el mismo SPACEWISE_SIGN_MODE, los exe que aun no
  llevan firma Authenticode, justo antes de comprimir. Con SPACEWISE_SIGN_MODE=none no firma nada.
  Despues compara el firmante con el del instalador (check-signatures.ps1) y falla si difiere.

.PARAMETER Version  Version sin `v` (nombre del zip).
.PARAMETER OutDir   Carpeta donde se deja el zip (se crea si falta).
.PARAMETER Release  Carpeta target\release (por defecto la del repo).
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [string]$Release
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Release) { $Release = Join-Path $repo 'target\release' }
$exes = @('Spacewise.exe', 'spacewise-cli.exe', 'spacewise-helper.exe') | ForEach-Object { Join-Path $Release $_ }
foreach ($e in $exes) { if (-not (Test-Path $e)) { throw "Falta $e" } }

$stage = Join-Path ([IO.Path]::GetTempPath()) ("portable-stage-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
try {
  Copy-Item $exes $stage
  Copy-Item (Join-Path $repo 'LICENSE') $stage
  Copy-Item (Join-Path $repo 'scripts\release\portable\LEEME.txt'), (Join-Path $repo 'scripts\release\portable\README.txt') $stage
  foreach ($name in 'Spacewise.exe', 'spacewise-cli.exe', 'spacewise-helper.exe') {
    $file = Join-Path $stage $name
    if ((Get-AuthenticodeSignature $file).Status -eq 'NotSigned') {
      & pwsh -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repo 'scripts\signing\sign.ps1') $file
      if ($LASTEXITCODE -ne 0) { throw "sign.ps1 fallo con $name" }
    }
  }
  New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
  $zip = Join-Path $OutDir "Spacewise-$Version-portable-x64.zip"
  if (Test-Path $zip) { Remove-Item $zip -Force }
  Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  $archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
  $names = @($archive.Entries | ForEach-Object { $_.FullName } | Sort-Object)
  $archive.Dispose()
  $expected = @('LEEME.txt', 'LICENSE', 'README.txt', 'Spacewise.exe', 'spacewise-cli.exe', 'spacewise-helper.exe') | Sort-Object
  if (($names -join '|') -ne ($expected -join '|')) {
    throw "El zip portable debe llevar exactamente $($expected -join ', ') y lleva $($names -join ', ')"
  }
  $setup = @(Get-ChildItem (Join-Path $Release 'bundle\nsis') -Filter '*-setup.exe')
  if ($setup.Count -ne 1) { throw "Se esperaba un instalador y hay $($setup.Count)" }
  & (Join-Path $PSScriptRoot 'check-signatures.ps1') -Installer $setup[0].FullName -Zip $zip -Release $Release
  Write-Host "Zip portable listo: $zip"
} finally {
  Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
}

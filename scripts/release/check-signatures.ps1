<#
.SYNOPSIS
  Falla si el instalador y los .exe del zip portable no llevan la misma firma Authenticode.

.DESCRIPTION
  Compara la huella del SignerCertificate del instalador con la de Spacewise.exe y spacewise-cli.exe
  del zip y, con -Release, el spacewise-cli.exe de target/release que va dentro del instalador. Si el instalador esta firmado, los dos exe deben llevar la misma huella. Si no lo esta
  (version sin Authenticode), ninguno de los tres puede llevar firma. El estado puede ser
  UnknownError con un certificado de prueba: lo que cuenta es la firma presente y el mismo firmante.
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string]$Installer,
  [Parameter(Mandatory = $true)][string]$Zip,
  # target/release: el spacewise-cli.exe que el instalador NSIS empaqueta con `File` (sin extraer el
  # instalador). Debe llevar la misma firma que el instalador y Spacewise.exe.
  [string]$Release
)
$ErrorActionPreference = 'Stop'
function Get-Signer([string]$file) {
  $s = Get-AuthenticodeSignature $file
  if ($s.Status -eq 'NotSigned' -or -not $s.SignerCertificate) { return '' }
  return $s.SignerCertificate.Thumbprint
}
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("sigcheck-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  Expand-Archive -Path $Zip -DestinationPath $tmp
  $want = Get-Signer $Installer
  $label = if ($want) { "firmado ($want)" } else { 'sin firma Authenticode' }
  Write-Host "Instalador: $label"
  $bad = @()
  foreach ($name in 'Spacewise.exe', 'spacewise-cli.exe', 'spacewise-helper.exe') {
    $got = Get-Signer (Join-Path $tmp $name)
    Write-Host ("{0} del zip: {1}" -f $name, $(if ($got) { "firmado ($got)" } else { 'sin firma Authenticode' }))
    if ($got -ne $want) { $bad += $name }
  }
  if ($Release) {
    foreach ($name in 'spacewise-cli.exe', 'spacewise-helper.exe') {
      $file = Join-Path $Release $name
      $got = Get-Signer $file
      Write-Host ("{0} del instalador ({1}): {2}" -f $name, $file, $(if ($got) { "firmado ($got)" } else { 'sin firma Authenticode' }))
      if ($got -ne $want) { $bad += "$name (instalador)" }
    }
  }
  if ($bad.Count -gt 0) { throw "La firma Authenticode de $($bad -join ', ') no coincide con la del instalador" }
  Write-Host "Firmas coherentes: instalador, exe del portable, CLI y ayudante del instalador, $label."
} finally {
  Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

<#
.SYNOPSIS
  Falla si el instalador y los .exe del zip portable no llevan la misma firma Authenticode.

.DESCRIPTION
  Compara la huella del SignerCertificate del instalador con la de Spacewise.exe y spacewise-cli.exe
  del zip. Si el instalador esta firmado, los dos exe deben llevar la misma huella. Si no lo esta
  (version sin Authenticode), ninguno de los tres puede llevar firma. El estado puede ser
  UnknownError con un certificado de prueba: lo que cuenta es la firma presente y el mismo firmante.
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string]$Installer,
  [Parameter(Mandatory = $true)][string]$Zip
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
  foreach ($name in 'Spacewise.exe', 'spacewise-cli.exe') {
    $got = Get-Signer (Join-Path $tmp $name)
    Write-Host ("{0} del zip: {1}" -f $name, $(if ($got) { "firmado ($got)" } else { 'sin firma Authenticode' }))
    if ($got -ne $want) { $bad += $name }
  }
  if ($bad.Count -gt 0) { throw "La firma Authenticode de $($bad -join ', ') no coincide con la del instalador" }
  Write-Host "Firmas coherentes: instalador y exe del portable, $label."
} finally {
  Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

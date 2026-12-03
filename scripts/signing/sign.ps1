# Signing entry point used by tauri.conf.json `signCommand` (T35). Reads everything from env vars;
# no credentials in the repo.
#   SPACEWISE_SIGN_MODE = none (default) | test | azure
#   test : SPACEWISE_TEST_CERT_THUMBPRINT (cert in CurrentUser\My, see new-test-cert.ps1). Local only.
#   azure: SPACEWISE_AZURE_DLIB (path to Azure.CodeSigning.Dlib.dll) and SPACEWISE_AZURE_METADATA
#          (path to metadata.json); auth through the usual AZURE_* env vars of the DefaultAzureCredential.
param([Parameter(Mandatory = $true)][string]$File)
$ErrorActionPreference = 'Stop'
$mode = if ($env:SPACEWISE_SIGN_MODE) { $env:SPACEWISE_SIGN_MODE } else { 'none' }
$ts = 'http://timestamp.acs.microsoft.com'
function Find-SignTool {
  $c = Get-Command signtool.exe -ErrorAction SilentlyContinue
  if ($c) { return $c.Source }
  $k = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1
  if ($k) { return $k.FullName }
  throw 'signtool.exe not found'
}
switch ($mode) {
  'none' { Write-Host "sign.ps1: SPACEWISE_SIGN_MODE=none, leaving $File unsigned"; exit 0 }
  'test' {
    if (-not $env:SPACEWISE_TEST_CERT_THUMBPRINT) { throw 'SPACEWISE_TEST_CERT_THUMBPRINT missing' }
    & (Find-SignTool) sign /fd SHA256 /sha1 $env:SPACEWISE_TEST_CERT_THUMBPRINT /tr 'http://timestamp.digicert.com' /td SHA256 $File
  }
  'azure' {
    if (-not $env:SPACEWISE_AZURE_DLIB -or -not $env:SPACEWISE_AZURE_METADATA) { throw 'SPACEWISE_AZURE_DLIB / SPACEWISE_AZURE_METADATA missing' }
    & (Find-SignTool) sign /v /fd SHA256 /tr $ts /td SHA256 /dlib $env:SPACEWISE_AZURE_DLIB /dmdf $env:SPACEWISE_AZURE_METADATA $File
  }
  default { throw "unknown SPACEWISE_SIGN_MODE '$mode'" }
}
if ($LASTEXITCODE -ne 0) { throw "signtool failed with $LASTEXITCODE" }

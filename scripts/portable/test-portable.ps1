<#
.SYNOPSIS
  Prueba local de la versión portable (REQ-079, T42): descomprime el zip en una carpeta temporal,
  crea el fichero `portable`, ejecuta el CLI y comprueba que todo lo escrito queda en `data\`.

.DESCRIPTION
  No toca la instalación normal ni `%LOCALAPPDATA%\Spacewise` real: el CLI y la app se lanzan con
  LOCALAPPDATA y APPDATA apuntando a carpetas nuevas del directorio temporal, y esas carpetas son
  las que se vigilan. Comprueba:
    1. `scan` con `portable` crea `data\` con `logs\` y no crea `Spacewise\` bajo LOCALAPPDATA.
    2. No aparecen `<LOCALAPPDATA>\<identifier>` ni `<APPDATA>\<identifier>`.
    3. `tasks remove-all` y `clean --task x` salen con código 2 (error de uso).
    4. `wait-idle` sale con 0 (la portable no toma `cli-running`).
    5. Sin `portable`, el CLI escribe en `<LOCALAPPDATA>\Spacewise` y no crea `data\`.
    6. Con `-RunApp`, la app arranca unos segundos y deja `data\EBWebView` y ninguna carpeta
       por defecto de Tauri.

.PARAMETER Zip
  Zip portable a probar. Si falta, se arma uno con los .exe de `target\release`.
.PARAMETER RunApp
  Arranca también Spacewise.exe (abre una ventana unos segundos).
.PARAMETER Work
  Carpeta de trabajo nueva. Por defecto, una carpeta temporal que se borra al terminar.
#>
[CmdletBinding()]
param(
  [string]$Zip,
  [switch]$RunApp,
  [string]$Work
)

$ErrorActionPreference = 'Stop'
$identifier = 'io.github.spacewise.app'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$ownWork = -not $Work
if ($ownWork) { $Work = Join-Path ([IO.Path]::GetTempPath()) ("spacewise-portable-" + [guid]::NewGuid().ToString('N')) }
if (Test-Path $Work) { throw "La carpeta de trabajo ya existe: $Work (usa una nueva)" }
New-Item -ItemType Directory -Path $Work | Out-Null
$failures = New-Object System.Collections.Generic.List[string]

function Check([bool]$ok, [string]$what) {
  if ($ok) { Write-Host "  ok    $what" } else { Write-Host "  FALLA $what"; $failures.Add($what) }
}

function Invoke-Cli([string]$exe, [string[]]$cliArgs, [hashtable]$envVars) {
  $psi = [System.Diagnostics.ProcessStartInfo]::new($exe)
  foreach ($a in $cliArgs) { $psi.ArgumentList.Add($a) }
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.UseShellExecute = $false
  foreach ($k in $envVars.Keys) { $psi.Environment[$k] = $envVars[$k] }
  $p = [System.Diagnostics.Process]::Start($psi)
  $out = $p.StandardOutput.ReadToEndAsync()
  $err = $p.StandardError.ReadToEndAsync()
  if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "Se colgó: $exe $cliArgs" }
  return [pscustomobject]@{ Code = $p.ExitCode; Out = $out.Result; Err = $err.Result }
}

try {
  # --- Zip de partida ---
  if (-not $Zip) {
    $stage = Join-Path $Work 'stage'
    New-Item -ItemType Directory -Path $stage | Out-Null
    foreach ($f in 'Spacewise.exe', 'spacewise-cli.exe') {
      $src = Join-Path $repo "target\release\$f"
      if (-not (Test-Path $src)) { throw "Falta $src (compila en release o pasa -Zip)" }
      Copy-Item $src $stage
    }
    Copy-Item (Join-Path $repo 'LICENSE') $stage
    Copy-Item (Join-Path $repo 'scripts\release\portable\LEEME.txt'), (Join-Path $repo 'scripts\release\portable\README.txt') $stage
    $Zip = Join-Path $Work 'Spacewise-test-portable-x64.zip'
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $Zip
  }
  $app = Join-Path $Work 'app'
  Expand-Archive -Path $Zip -DestinationPath $app
  Check (-not (Test-Path (Join-Path $app 'portable'))) 'el zip no trae el fichero portable'
  $cli = Join-Path $app 'spacewise-cli.exe'

  # Árbol de prueba pequeño y entorno aislado (LOCALAPPDATA y APPDATA nuevos).
  $tree = Join-Path $Work 'arbol'
  New-Item -ItemType Directory -Path $tree | Out-Null
  1..5 | ForEach-Object { Set-Content -Path (Join-Path $tree "f$_.txt") -Value ('x' * 1000) }
  $local = Join-Path $Work 'local'; $roaming = Join-Path $Work 'roaming'
  New-Item -ItemType Directory -Path $local, $roaming | Out-Null
  $envVars = @{ LOCALAPPDATA = $local; APPDATA = $roaming }

  # --- Sin `portable`: datos en LOCALAPPDATA ---
  Write-Host 'Sin fichero portable'
  $r = Invoke-Cli $cli @('scan', $tree) $envVars
  Check ($r.Code -eq 0) "scan sale con 0 (salió con $($r.Code): $($r.Err.Trim()))"
  Check (Test-Path (Join-Path $local 'Spacewise\logs')) 'los datos van a LOCALAPPDATA\Spacewise'
  Check (-not (Test-Path (Join-Path $app 'data'))) 'no se crea data\ sin el fichero portable'
  Remove-Item -Recurse -Force (Join-Path $local 'Spacewise')

  # --- Con `portable` en una carpeta abierta a otros usuarios: se rechaza (F1 de T38) ---
  Write-Host 'Portable en una carpeta que otros pueden escribir'
  $me = "$env:USERDOMAIN\$env:USERNAME"
  New-Item -ItemType File -Path (Join-Path $app 'portable') | Out-Null
  & icacls $app /grant '*S-1-1-0:(OI)(CI)M' | Out-Null
  # `scan` solo escribe un registro de mejor esfuerzo; `plan` necesita la carpeta de datos y se niega.
  $r = Invoke-Cli $cli @('plan', $tree) $envVars
  Check ($r.Code -ne 0) "plan se niega con la carpeta abierta (salió con $($r.Code))"
  Check (($r.Err + $r.Out) -match 'carpeta del programa') 'el motivo habla de la carpeta del programa'
  Check (-not (Test-Path (Join-Path $app 'data'))) 'no se crea data\ en una carpeta abierta'
  # Se cierra la carpeta del programa: solo el usuario y SYSTEM.
  & icacls $app /remove '*S-1-1-0' | Out-Null
  & icacls $app /inheritance:r /grant:r "$($me):(OI)(CI)F" '*S-1-5-18:(OI)(CI)F' | Out-Null

  # --- Con `portable` en una carpeta cerrada: todo en data\ ---
  Write-Host 'Con fichero portable'
  $r = Invoke-Cli $cli @('scan', $tree) $envVars
  Check ($r.Code -eq 0) "scan sale con 0 (salió con $($r.Code): $($r.Err.Trim()))"
  Check (Test-Path (Join-Path $app 'data\logs')) 'data\logs existe junto al exe'
  Check (-not (Test-Path (Join-Path $local 'Spacewise'))) 'no se crea LOCALAPPDATA\Spacewise'
  Check (-not (Test-Path (Join-Path $local $identifier))) 'no existe LOCALAPPDATA\<identifier>'
  Check (-not (Test-Path (Join-Path $roaming $identifier))) 'no existe APPDATA\<identifier>'

  # La DACL de data\ es protegida: sin herencia y sin Todos/Usuarios.
  $acl = Get-Acl (Join-Path $app 'data')
  Check ($acl.AreAccessRulesProtected) 'data\ tiene la DACL protegida (sin herencia)'
  $names = @($acl.Access | ForEach-Object { $_.IdentityReference.Value })
  Check (-not ($names | Where-Object { $_ -match 'Everyone|Todos|BUILTIN\\Users|Usuarios|Authenticated' })) "data\ no da acceso a Todos ni a Usuarios ($($names -join ', '))"

  Write-Host 'Sin tareas programadas'
  $r = Invoke-Cli $cli @('tasks', 'remove-all') $envVars
  Check ($r.Code -eq 2) "tasks remove-all sale con 2 (salió con $($r.Code))"
  $r = Invoke-Cli $cli @('clean', '--task', 'x') $envVars
  Check ($r.Code -eq 2) "clean --task sale con 2 (salió con $($r.Code))"
  $r = Invoke-Cli $cli @('wait-idle', '--timeout', '0') $envVars
  Check ($r.Code -eq 0) "wait-idle sale con 0 (salió con $($r.Code))"

  # --- App (opcional) ---
  if ($RunApp) {
    Write-Host 'App portable'
    $psi = [System.Diagnostics.ProcessStartInfo]::new((Join-Path $app 'Spacewise.exe'))
    $psi.UseShellExecute = $false
    foreach ($k in $envVars.Keys) { $psi.Environment[$k] = $envVars[$k] }
    $p = [System.Diagnostics.Process]::Start($psi)
    try {
      Start-Sleep -Seconds 12
      Check (-not $p.HasExited) 'la app sigue abierta'
      Check (Test-Path (Join-Path $app 'data\EBWebView')) 'data\EBWebView existe'
      Check (-not (Test-Path (Join-Path $local $identifier))) 'la app no crea LOCALAPPDATA\<identifier>'
      Check (-not (Test-Path (Join-Path $roaming $identifier))) 'la app no crea APPDATA\<identifier>'
    } finally {
      if (-not $p.HasExited) { $p.Kill($true); $p.WaitForExit(10000) | Out-Null }
      # Los msedgewebview2.exe hijos de la prueba se cierran con el árbol; margen para soltar ficheros.
      Start-Sleep -Seconds 2
    }
  }
}
finally {
  if ($ownWork -and (Test-Path $Work)) { Remove-Item -Recurse -Force $Work -ErrorAction SilentlyContinue }
}

if ($failures.Count -gt 0) {
  Write-Host "`n$($failures.Count) comprobación(es) fallaron."
  exit 1
}
Write-Host "`nTodo bien."

# Prueba del gancho de actualizacion del instalador (T35, REQ-072).
#   1. instala en la carpeta fija (`/S`);
#   2. registra una tarea en `\Spacewise\<SID>\` con el CLI instalado;
#   3. ejecuta el instalador otra vez con `/S /UPDATE` y comprueba que la tarea sigue;
#   4. desinstala (`uninstall.exe /S`) y comprueba que la tarea, la carpeta, la clave de
#      desinstalacion y el acceso directo ya no estan.
# Toca la instalacion real del usuario actual (carpeta fija, HKCU, menu Inicio). Se niega a correr si
# ya hay una instalacion o tareas de Spacewise, y al terminar deja la maquina limpia, tambien si falla.
# Uso: pwsh -NoProfile -File scripts/installer/test-update-hook.ps1 [-Installer <ruta>]
param([string]$Installer)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $Installer) {
  $Installer = Get-ChildItem (Join-Path $root 'target\release\bundle\nsis') -Filter '*-setup.exe' |
    Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $Installer -or -not (Test-Path -LiteralPath $Installer)) { throw 'No se encuentra el instalador' }

$installDir = Join-Path $env:LOCALAPPDATA 'Programs\Spacewise'
$uninstKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Spacewise'
$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Spacewise.lnk'
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$taskPath = "\Spacewise\$sid\"
$taskName = 'test-update-hook'

function Get-SpacewiseTask { Get-ScheduledTask -TaskPath '\Spacewise\*' -ErrorAction SilentlyContinue }
function Assert-That([bool]$Condition, [string]$Message) {
  if (-not $Condition) { throw "FALLO: $Message" }
  Write-Host "ok: $Message"
}
function Wait-Until([scriptblock]$Condition, [int]$Seconds = 90) {
  $end = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $end) { if (& $Condition) { return $true }; Start-Sleep -Milliseconds 500 }
  return $false
}
function Remove-Everything {
  # Limpieza de seguridad: solo lo que esta prueba pudo dejar.
  $u = Join-Path $installDir 'uninstall.exe'
  if (Test-Path -LiteralPath $u) {
    Start-Process -FilePath $u -ArgumentList '/S' -Wait
    [void](Wait-Until { -not (Test-Path -LiteralPath $installDir) } 60)
  }
  Get-SpacewiseTask | Where-Object { $_.TaskName -eq $taskName } |
    ForEach-Object { Unregister-ScheduledTask -TaskPath $_.TaskPath -TaskName $_.TaskName -Confirm:$false }
  $svc = New-Object -ComObject 'Schedule.Service'; $svc.Connect()
  try { $svc.GetFolder("\Spacewise\$sid").GetTasks(0).Count | Out-Null; $svc.GetFolder('\Spacewise').DeleteFolder($sid, 0) } catch {}
  try { if ($svc.GetFolder('\Spacewise').GetFolders(0).Count -eq 0 -and $svc.GetFolder('\Spacewise').GetTasks(0).Count -eq 0) { $svc.GetFolder('\').DeleteFolder('Spacewise', 0) } } catch {}
  if (Test-Path -LiteralPath $installDir) { Remove-Item -LiteralPath $installDir -Recurse -Force }
  if (Test-Path $uninstKey) { Remove-Item $uninstKey -Recurse -Force }
  if (Test-Path -LiteralPath $shortcut) { Remove-Item -LiteralPath $shortcut -Force }
}

# Estado inicial: nada de Spacewise.
Assert-That (-not (Test-Path -LiteralPath $installDir)) 'no hay carpeta Programs\Spacewise antes de empezar'
Assert-That (-not (Test-Path $uninstKey)) 'no hay clave Uninstall\Spacewise antes de empezar'
Assert-That (-not (Get-SpacewiseTask)) 'no hay tareas \Spacewise\ antes de empezar'

try {
  # 1. Instalacion nueva.
  $p = Start-Process -FilePath $Installer -ArgumentList '/S' -Wait -PassThru
  Assert-That ($p.ExitCode -eq 0) "instalacion silenciosa terminada con codigo $($p.ExitCode)"
  Assert-That (Test-Path (Join-Path $installDir 'Spacewise.exe')) 'se instalo Spacewise.exe'
  $cli = Join-Path $installDir 'spacewise-cli.exe'
  Assert-That (Test-Path $cli) 'se instalo spacewise-cli.exe'
  Assert-That (Test-Path (Join-Path $installDir 'spacewise-helper.exe')) 'se instalo spacewise-helper.exe junto a Spacewise.exe'
  Assert-That (-not (Test-Path (Join-Path $installDir 'spacewise-app.exe'))) 'no hay spacewise-app.exe'
  Assert-That (Test-Path $uninstKey) 'existe la clave Uninstall\Spacewise'
  Assert-That (Test-Path -LiteralPath $shortcut) 'existe el acceso directo del menu Inicio'
  $target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
  Assert-That ($target -ieq (Join-Path $installDir 'Spacewise.exe')) 'el acceso directo abre Spacewise.exe'

  # 2. Tarea de usuario en su carpeta del Programador, con el CLI instalado.
  $action = New-ScheduledTaskAction -Execute $cli -Argument 'clean --task test-update-hook'
  $trigger = New-ScheduledTaskTrigger -Daily -At '03:00'
  Register-ScheduledTask -TaskPath $taskPath -TaskName $taskName -Action $action -Trigger $trigger | Out-Null
  Assert-That ([bool](Get-ScheduledTask -TaskPath $taskPath -TaskName $taskName -ErrorAction SilentlyContinue)) "la tarea existe en $taskPath"

  # 3. Actualizacion: la tarea se conserva.
  $p = Start-Process -FilePath $Installer -ArgumentList '/S', '/UPDATE' -Wait -PassThru
  Assert-That ($p.ExitCode -eq 0) "actualizacion (/S /UPDATE) terminada con codigo $($p.ExitCode)"
  Assert-That ([bool](Get-ScheduledTask -TaskPath $taskPath -TaskName $taskName -ErrorAction SilentlyContinue)) 'la tarea sigue tras la actualizacion'
  Assert-That (Test-Path (Join-Path $installDir 'Spacewise.exe')) 'Spacewise.exe sigue instalado tras la actualizacion'

  # 4. Desinstalacion: la tarea desaparece. uninstall.exe se copia a una carpeta temporal y vuelve
  #    enseguida, asi que se espera a que desaparezca la carpeta.
  Start-Process -FilePath (Join-Path $installDir 'uninstall.exe') -ArgumentList '/S' -Wait
  Assert-That (Wait-Until { -not (Test-Path -LiteralPath $installDir) }) 'la desinstalacion borro la carpeta Programs\Spacewise (con spacewise-helper.exe)'
  Assert-That (-not (Get-ScheduledTask -TaskPath $taskPath -TaskName $taskName -ErrorAction SilentlyContinue)) 'la tarea ya no existe tras desinstalar'
  Assert-That (-not (Get-SpacewiseTask)) 'no queda ninguna tarea \Spacewise\'
  Assert-That (-not (Test-Path $uninstKey)) 'la clave Uninstall\Spacewise desaparecio'
  Assert-That (-not (Test-Path -LiteralPath $shortcut)) 'el acceso directo desaparecio'
  Write-Host 'PRUEBA SUPERADA'
}
finally {
  Remove-Everything
  Write-Host 'Limpieza final hecha.'
}

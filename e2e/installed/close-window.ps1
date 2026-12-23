# Helper of close.mjs. Runs on the hidden desktop (through on-desktop.ps1): sends the real close of
# the window to the test copy (WM_CLOSE to its main window, what the X does), reads the native
# dialog with UI Automation and presses the button it is told to.
#
# Environment: SW_APP (executable of the test copy, nothing else is touched), SW_SIGNALS (folder of
# the `ready`, `go`, `seen.json` and `press` files shared with close.mjs), SW_PRESS (name of the
# button to press, or empty).
param([Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
$app = $env:SW_APP
$signals = $env:SW_SIGNALS
$press = $env:SW_PRESS
$result = [ordered]@{ error = $null; windows = @(); dialog = $null; exited = $false; dialogSeenLater = $false }

function Save($file, $value) {
  # Written aside and renamed, so close.mjs never reads half a file.
  Set-Content -LiteralPath "$file.tmp" -Value ($value | ConvertTo-Json -Depth 5 -Compress) -Encoding utf8
  Move-Item -LiteralPath "$file.tmp" -Destination $file -Force
}

try {
  Add-Type -AssemblyName UIAutomationClient
  Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class CloseWin {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string Class(IntPtr h) { var s = new StringBuilder(128); GetClassName(h, s, 128); return s.ToString(); }
  public static string Title(IntPtr h) { var s = new StringBuilder(256); GetWindowText(h, s, 256); return s.ToString(); }
  public static List<IntPtr> Of(uint[] pids) {
    var found = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (Array.IndexOf(pids, p) >= 0 && IsWindowVisible(h)) found.Add(h); return true; }, IntPtr.Zero);
    return found;
  }
}
'@

  # The processes are looked up once, by executable path: only the copy of this run.
  function CopyProcess {
    Get-CimInstance Win32_Process -Filter "Name='Spacewise.exe'" | Where-Object ExecutablePath -eq $app |
      ForEach-Object { Get-Process -Id $_.ProcessId }
  }
  function WaitFile($file, $seconds) {
    $end = (Get-Date).AddSeconds($seconds)
    while (-not (Test-Path -LiteralPath $file)) {
      if ((Get-Date) -gt $end) { throw "no signal $file in $seconds s" }
      Start-Sleep -Milliseconds 50
    }
  }
  function FindDialog($pids) {
    foreach ($h in [CloseWin]::Of($pids)) { if ([CloseWin]::Class($h) -eq '#32770') { return $h } }
    return [IntPtr]::Zero
  }

  Set-Content -LiteralPath (Join-Path $signals 'ready') -Value ''
  WaitFile (Join-Path $signals 'go') 240

  $process = @(CopyProcess)
  if ($process.Count -ne 1) { throw "expected one process of the copy, found $($process.Count)" }
  $process = $process[0]
  $null = $process.Handle
  $pids = [uint32[]]@($process.Id)
  $windows = [CloseWin]::Of($pids)
  $result.windows = @($windows | ForEach-Object { '{0}:{1}' -f [CloseWin]::Class($_), [CloseWin]::Title($_) })
  # The main window: visible, with no owner, and not a dialog.
  $main = @($windows | Where-Object { [CloseWin]::GetWindow($_, 4) -eq [IntPtr]::Zero -and [CloseWin]::Class($_) -ne '#32770' -and [CloseWin]::Title($_) -eq 'Spacewise' })
  if ($main.Count -ne 1) { throw "main window not found: $($result.windows -join ', ')" }

  $clock = [System.Diagnostics.Stopwatch]::StartNew()
  if (-not [CloseWin]::PostMessage($main[0], 0x10, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'WM_CLOSE not posted' }

  $dialog = [IntPtr]::Zero
  while ($clock.Elapsed.TotalSeconds -lt 20 -and -not $process.HasExited -and $dialog -eq [IntPtr]::Zero) {
    $dialog = FindDialog $pids
    if ($dialog -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 100 }
  }

  if ($dialog -ne [IntPtr]::Zero) {
    $result.dialogSeenLater = $true
    # The content of a task dialog is built after the window shows up.
    $end = (Get-Date).AddSeconds(5)
    do {
      Start-Sleep -Milliseconds 150
      $root = [System.Windows.Automation.AutomationElement]::FromHandle($dialog)
      $all = @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition))
      $buttons = @($all | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.Button' -or $_.Current.ClassName -eq 'CCPushButton' })
    } while ($buttons.Count -lt 2 -and (Get-Date) -lt $end)
    $result.dialog = [ordered]@{
      title   = [CloseWin]::Title($dialog)
      texts   = @($all | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.Text' } | ForEach-Object { $_.Current.Name })
      buttons = @($buttons | ForEach-Object { $_.Current.Name })
      seconds = [math]::Round($clock.Elapsed.TotalSeconds, 2)
    }
    # The window must hold while the question is open.
    Start-Sleep -Milliseconds 1500
    $result.dialog.aliveWhileAsking = -not $process.HasExited
    $result.dialog.stillOpen = (FindDialog $pids) -ne [IntPtr]::Zero
    Save (Join-Path $signals 'seen.json') $result
    if ($press) {
      WaitFile (Join-Path $signals 'press') 60
      if (@($result.dialog.buttons) -cnotcontains $press) { throw "no button '$press'" }
      # TDM_CLICK_BUTTON: 1001 is the primary button, 2 (IDCANCEL) the one that stays.
      $id = if ($press -ceq 'Parar y cerrar') { 1001 } else { 2 }
      $pressed = [System.Diagnostics.Stopwatch]::StartNew()
      [void][CloseWin]::SendMessage($dialog, 0x466, [IntPtr]$id, [IntPtr]::Zero)
      $end = (Get-Date).AddSeconds(5)
      while ((Get-Date) -lt $end -and -not $process.HasExited -and (FindDialog $pids) -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 100 }
      $result.dialog.gone = $process.HasExited -or (FindDialog $pids) -eq [IntPtr]::Zero
      if ($id -eq 1001) {
        $result.exited = $process.WaitForExit(300000)
        $result.secondsToExit = [math]::Round($pressed.Elapsed.TotalSeconds, 2)
      }
    }
  } else {
    $result.exited = $process.HasExited
    $result.secondsToExit = [math]::Round($clock.Elapsed.TotalSeconds, 2)
    Save (Join-Path $signals 'seen.json') $result
  }
} catch {
  $result.error = [string]$_
  Save (Join-Path $signals 'seen.json') $result
}
Save $Output $result

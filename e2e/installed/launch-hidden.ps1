# Opens the app on a Windows desktop of its own, so its window never shows up or takes the focus
# from whoever is using the computer. Native dialogs open there too. Prints the PID and waits
# until the app ends: run it in the background.
#
#   pwsh -NoProfile -File e2e/installed/launch-hidden.ps1 <exe> [port]
param([Parameter(Mandatory)][string]$Exe, [int]$Port = 9333)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class HiddenDesktop {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct STARTUPINFO {
    public int cb; public string lpReserved; public string lpDesktop; public string lpTitle;
    public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
    public short wShowWindow, cbReserved2;
    public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int pid, tid; }
  [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr sa);
  [DllImport("user32", SetLastError = true)]
  static extern IntPtr GetProcessWindowStation();
  [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern bool GetUserObjectInformationW(IntPtr h, int index, System.Text.StringBuilder info, int length, out int needed);
  // The window station of this process: "WinSta0" for someone at the computer, another one for a
  // service such as a CI runner. A desktop only exists inside the station that created it.
  static string Station() {
    var name = new System.Text.StringBuilder(256);
    int needed;
    if (!GetUserObjectInformationW(GetProcessWindowStation(), 2, name, name.Capacity * 2, out needed)) throw new Win32Exception();
    return name.ToString();
  }
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern bool CreateProcessW(string app, string cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags,
    IntPtr env, string cwd, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
  public static int Start(string exe, string desktop) {
    const uint GENERIC_ALL = 0x10000000;
    // The handle stays open while this process lives.
    if (CreateDesktopW(desktop, IntPtr.Zero, IntPtr.Zero, 0, GENERIC_ALL, IntPtr.Zero) == IntPtr.Zero) throw new Win32Exception();
    var si = new STARTUPINFO { lpDesktop = Station() + "\\" + desktop };
    si.cb = Marshal.SizeOf(si);
    PROCESS_INFORMATION pi;
    if (!CreateProcessW(exe, null, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref si, out pi)) throw new Win32Exception();
    return pi.pid;
  }
}
'@
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
# SPACEWISE_E2E_PLAIN=1 opens it the ordinary way instead: for a machine nobody is sitting at, such
# as a CI runner, whose window station has no room for a desktop of our own (the app ends with a
# panic there).
if ($env:SPACEWISE_E2E_PLAIN -eq '1') {
  # Not Start-Process: it goes through the shell, and the app would not get the variable above.
  $start = [System.Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe).Path)
  $start.UseShellExecute = $false
  $process = [System.Diagnostics.Process]::Start($start)
} else {
  $process = Get-Process -Id ([HiddenDesktop]::Start((Resolve-Path $Exe).Path, 'spacewise-e2e'))
}
Write-Output $process.Id
$null = $process.Handle
$process.WaitForExit()
Write-Output ('exit code 0x{0:X8}' -f $process.ExitCode)

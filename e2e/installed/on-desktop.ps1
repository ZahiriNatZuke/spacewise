# Runs a PowerShell script on the hidden desktop of launch-hidden.ps1, where the app and its native
# dialogs live: UI Automation and EnumWindows only see the windows of their own desktop. Waits for
# it and prints what it wrote.
#
#   pwsh -NoProfile -File e2e/installed/on-desktop.ps1 <script.ps1> <output.txt> [seconds]
param(
  [Parameter(Mandatory)][string]$Script,
  [Parameter(Mandatory)][string]$Output,
  [int]$Seconds = 60
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class OnDesktop {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct STARTUPINFO {
    public int cb; public string lpReserved; public string lpDesktop; public string lpTitle;
    public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
    public short wShowWindow, cbReserved2;
    public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int pid, tid; }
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
  [DllImport("kernel32", SetLastError = true)]
  static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
  public static void Run(string cmd, string desktop, uint ms) {
    var si = new STARTUPINFO { lpDesktop = Station() + "\\" + desktop };
    si.cb = Marshal.SizeOf(si);
    PROCESS_INFORMATION pi;
    const uint CREATE_NO_WINDOW = 0x08000000;
    if (!CreateProcessW(null, cmd, IntPtr.Zero, IntPtr.Zero, false, CREATE_NO_WINDOW, IntPtr.Zero, null, ref si, out pi))
      throw new Win32Exception();
    WaitForSingleObject(pi.hProcess, ms);
    CloseHandle(pi.hThread); CloseHandle(pi.hProcess);
  }
}
'@
$pwsh = (Get-Process -Id $PID).Path
Remove-Item -LiteralPath $Output -ErrorAction SilentlyContinue
[OnDesktop]::Run("`"$pwsh`" -NoProfile -NonInteractive -File `"$Script`" `"$Output`"", 'spacewise-e2e', [uint32]($Seconds * 1000))
if (Test-Path -LiteralPath $Output) { Get-Content -LiteralPath $Output -Raw } else { '' }

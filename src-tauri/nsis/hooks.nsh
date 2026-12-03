; Spacewise NSIS hooks (T35). Per-user install, fixed folder, no third-party plugins.
; Macros are called by Tauri's NSIS template; $UpdateMode is 1 during an updater run.

!include "x64.nsh"
!include "WinVer.nsh"

!macro NSIS_HOOK_PREINSTALL
  ; REQ-044/045: refuse 32-bit Windows and builds older than 19045 (Windows 10 22H2).
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Spacewise requires 64-bit Windows."
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastBuild} 19045
    MessageBox MB_OK|MB_ICONSTOP "Spacewise requires Windows 10 22H2 (build 19045) or later."
    Abort
  ${EndIf}

  ; REQ-072: before copying, wait for a running installed CLI (first install: nothing to do).
  ${If} ${FileExists} "$INSTDIR\spacewise-cli.exe"
    ExecWait '"$INSTDIR\spacewise-cli.exe" wait-idle --timeout 60 --kill-on-timeout' $0
    DetailPrint "spacewise-cli wait-idle exit code: $0"
    ${If} $0 = 4
      MessageBox MB_OK|MB_ICONSTOP "Spacewise is still busy and could not be closed. Close it and run the installer again."
      Abort
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; spacewise-cli.exe (File in installer.nsi) and set-aumid.ps1 (bundle resource) sit next to the app.
  ; The Start menu shortcut gets the AppUserModelID the toasts use (REQ-069), with stock
  ; PowerShell/COM, no plugin. A failure only costs the toast, so it is logged, not fatal.
  nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\set-aumid.ps1" "$SMPROGRAMS\${PRODUCTNAME}.lnk" "io.github.spacewise.app"'
  Pop $0
  DetailPrint "AppUserModelID exit code: $0"
  Delete "$INSTDIR\set-aumid.ps1"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; REQ-072: wait for a running CLI before deleting its files.
  ${If} ${FileExists} "$INSTDIR\spacewise-cli.exe"
    ExecWait '"$INSTDIR\spacewise-cli.exe" wait-idle --timeout 60 --kill-on-timeout' $0
    DetailPrint "spacewise-cli wait-idle exit code: $0"
    ; Tasks go only on a real uninstall, never on an update. Runs as the user (per-user install).
    ${If} $UpdateMode <> 1
      ExecWait '"$INSTDIR\spacewise-cli.exe" tasks remove-all' $0
      ; Exit 1 is a warning (some task could not be removed), not an error.
      DetailPrint "spacewise-cli tasks remove-all exit code: $0"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend

; Exec powershell.exe en un comentario no cuenta.
!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\cli.exe" wait-idle' $0
  nsExec::Exec '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -File x.ps1'
  nsExec::ExecToLog /TIMEOUT=5000 '"$WINDIR\System32\cmd.exe" /c echo ok'
!macroend

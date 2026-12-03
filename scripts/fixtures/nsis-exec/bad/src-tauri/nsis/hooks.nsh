!macro NSIS_HOOK_POSTINSTALL
  ExecWait '"$INSTDIR\cli.exe" wait-idle' $0
  nsExec::Exec 'powershell.exe -NoProfile -File x.ps1'
!macroend

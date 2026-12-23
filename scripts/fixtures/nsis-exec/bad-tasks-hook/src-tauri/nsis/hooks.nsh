!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\spacewise-cli.exe" tasks remove-all' $0
  ${EndIf}
!macroend

Section Uninstall
  !insertmacro CheckIfAppIsRunning "$INSTDIR\app.exe" "App"
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\spacewise-cli.exe" tasks remove-all' $0
    ExecWait '"$INSTDIR\spacewise-cli.exe" wait-idle --timeout 60 --kill-on-timeout' $0
  ${EndIf}
  ${If} $DeleteAppDataCheckboxState = 1
    ExecWait '"$INSTDIR\spacewise-cli.exe" data clear --yes' $0
  ${EndIf}
  Delete "$INSTDIR\spacewise-cli.exe"
SectionEnd

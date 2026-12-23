Section Uninstall
  !insertmacro CheckIfAppIsRunning "$INSTDIR\app.exe" "App"
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\spacewise-cli.exe" tasks remove-all' $0
  ${EndIf}
  ${If} $DeleteAppDataCheckboxState = 1
  ${EndIf}
  Delete "$INSTDIR\spacewise-cli.exe"
SectionEnd

Section Uninstall
  !insertmacro CheckIfAppIsRunning "$INSTDIR\app.exe" "App"
  Delete "$INSTDIR\spacewise-cli.exe"
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ExecWait '"$INSTDIR\spacewise-cli.exe" data clear --yes' $0
  ${EndIf}
SectionEnd

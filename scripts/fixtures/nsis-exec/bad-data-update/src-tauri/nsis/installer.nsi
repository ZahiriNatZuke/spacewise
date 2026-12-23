Section Uninstall
  !insertmacro CheckIfAppIsRunning "$INSTDIR\app.exe" "App"
  ${If} $DeleteAppDataCheckboxState = 1
    ExecWait '"$INSTDIR\spacewise-cli.exe" data clear --yes' $0
  ${EndIf}
  Delete "$INSTDIR\spacewise-cli.exe"
SectionEnd

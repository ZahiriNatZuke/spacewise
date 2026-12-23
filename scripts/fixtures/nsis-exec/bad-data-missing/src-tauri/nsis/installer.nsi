Section Uninstall
  !insertmacro CheckIfAppIsRunning "$INSTDIR\app.exe" "App"
  ${If} $DeleteAppDataCheckboxState = 1
  ${EndIf}
  Delete "$INSTDIR\spacewise-cli.exe"
SectionEnd

!macro NSIS_HOOK_PREUNINSTALL
	${If} $UpdateMode <> 1
		${If} $DeleteAppDataCheckboxState = 1
			nsExec::Exec '"$INSTDIR\claude-halo.exe" teardown'
		${Else}
			nsExec::Exec '"$INSTDIR\claude-halo.exe" teardown --keep-data'
		${EndIf}
	${EndIf}
!macroend
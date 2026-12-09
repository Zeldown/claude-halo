!macro NSIS_HOOK_POSTINSTALL
	nsExec::Exec '"$INSTDIR\claude-halo.exe" restore'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
	${If} $UpdateMode <> 1
	${AndIf} $EXEDIR != $INSTDIR
		${If} $DeleteAppDataCheckboxState = 1
			nsExec::Exec '"$INSTDIR\claude-halo.exe" teardown'
		${Else}
			nsExec::Exec '"$INSTDIR\claude-halo.exe" teardown --keep-data'
		${EndIf}
	${EndIf}
!macroend
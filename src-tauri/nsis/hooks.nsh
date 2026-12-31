!macro NSIS_HOOK_PREINSTALL
  ; Cleanly stop any running Hint process before replacing binaries.
  DetailPrint "Stopping running Hint application..."
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM hint.exe'
  Pop $0
  Sleep 400
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Reserved for future Hint model directory / shell integration hooks.
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM hint.exe /T'
  Pop $0
  Sleep 400
!macroend

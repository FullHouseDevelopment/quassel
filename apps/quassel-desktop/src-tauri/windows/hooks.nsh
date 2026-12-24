; Quassel bleibt nach Schließen oft nur im Tray — vor Install/Deinstall sauber beenden,
; damit kein zweites Fenster und kein hängender Prozess die App-Daten sperrt.

!macro _quassel_kill_running
  DetailPrint "Beende laufende Quassel-Prozesse..."
  nsExec::ExecToLog 'taskkill /F /T /IM Quassel.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /T /IM quassel-desktop.exe'
  Pop $0
  Sleep 800
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro _quassel_kill_running
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro _quassel_kill_running
!macroend
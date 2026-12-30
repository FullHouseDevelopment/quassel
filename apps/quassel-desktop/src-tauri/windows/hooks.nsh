; Nur vor Deinstallation: Tray-Instanzen sanft beenden.
; Installation/Update: Tauri Restart Manager (CheckIfAppIsRunning) — kein taskkill /T.

!macro NSIS_HOOK_PREUNINSTALL
  DetailPrint "Beende laufende Quassel-Prozesse (falls vorhanden)..."
  nsis_tauri_utils::KillProcessCurrentUser "Quassel.exe"
  Pop $0
  nsis_tauri_utils::KillProcessCurrentUser "quassel-desktop.exe"
  Pop $0
  Sleep 500
!macroend
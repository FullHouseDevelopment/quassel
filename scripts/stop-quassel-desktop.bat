@echo off
setlocal EnableExtensions
REM Beendet Dev-/Debug-Instanzen (haengen oft nach abgebrochenem tauri dev noch offen).
taskkill /F /IM quassel-desktop.exe >nul 2>&1
endlocal
exit /b 0
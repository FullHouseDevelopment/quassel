@echo off
setlocal EnableExtensions
cd /d "%~dp0\.."
echo === Quassel Installer-Suche ===
echo.
for %%D in (
  "target\release\bundle\nsis"
  "apps\quassel-desktop\src-tauri\target\release\bundle\nsis"
  "legacy\quassel-0.2\src-tauri\target\release\bundle\nsis"
) do (
  if exist %%D (
    echo Ordner: %CD%\%%~D
    dir /o-d %%D\*.exe 2>nul
    echo.
  )
)
echo Neu bauen: scripts\build-release.bat
echo Nur Entwicklung: quassel-dev.bat ^(legt KEINEN Installer an^)
pause
@echo off
setlocal EnableExtensions
cd /d "%~dp0\.."

echo === Quassel Release-Build (frischer Installer) ===
echo App: apps\quassel-desktop  —  Version laut tauri.conf.json
echo.

call "%~dp0ensure-msvc-env.bat"
if errorlevel 1 exit /b 1

call "%~dp0ensure-nsis.bat"
if errorlevel 1 exit /b 1

echo [Icons] Aus logo.png ^(Repo-Root^) ...
call npm run tauri icon -w quassel-desktop -- "%CD%\logo.png"
if errorlevel 1 exit /b 1

if not exist "apps\quassel-desktop\src-tauri\updater.pub" (
  echo [INFO] Ohne updater.pub: Release-Installer ohne signierte Auto-Updates ^(GitLab-Check im UI bleibt^).
)

call "%~dp0verify-dev.bat"
if errorlevel 1 exit /b 1

echo [Release] npm run tauri:build -- --bundles nsis ...
call npm run tauri:build -w quassel-desktop -- --bundles nsis
if errorlevel 1 exit /b 1

set "OUT1=apps\quassel-desktop\src-tauri\target\release\bundle\nsis"
set "OUT2=target\release\bundle\nsis"
set "OUT3=apps\quassel-desktop\src-tauri\target\release\bundle\nsis"
set "FOUND=0"

echo.
echo === Ergebnis ===
if exist "%OUT1%\*.exe" (
  set "FOUND=1"
  echo Installer:
  echo   %CD%\%OUT1%
  dir /o-d "%OUT1%\*.exe"
)
if exist "%OUT2%\*.exe" (
  set "FOUND=1"
  echo Installer:
  echo   %CD%\%OUT2%
  dir /o-d "%OUT2%\*.exe"
)
if exist "%OUT3%\*.exe" (
  set "FOUND=1"
  echo Installer:
  echo   %CD%\%OUT3%
  dir /o-d "%OUT3%\*.exe"
)

if "%FOUND%"=="0" (
  echo [FEHLER] Keine setup.exe erzeugt. NSIS pruefen: scripts\ensure-nsis.bat
  echo          Nur Entwicklung: quassel-dev.bat
  echo          Veraltet ^(nicht nutzen^): legacy\quassel-0.2\...\Quassel_0.1.0_...
  exit /b 1
)

call "%~dp0verify-installer-nsis.bat"
if errorlevel 1 exit /b 1

echo.
echo Diese setup.exe an Freunde geben. In der App: Einstellungen -^> App-Version pruefen.
exit /b 0
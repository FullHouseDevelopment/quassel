@echo off
setlocal EnableExtensions

set "NSIS_BIN="
if exist "C:\Program Files (x86)\NSIS\makensis.exe" set "NSIS_BIN=C:\Program Files (x86)\NSIS"
if exist "C:\Program Files\NSIS\makensis.exe" set "NSIS_BIN=C:\Program Files\NSIS"
if not "%NSIS_BIN%"=="" set "PATH=%NSIS_BIN%;%PATH%"

where makensis >nul 2>&1
if %ERRORLEVEL%==0 goto found

echo [NSIS] makensis fehlt — fuer setup.exe wird NSIS benoetigt.
where winget >nul 2>&1
if not %ERRORLEVEL%==0 (
  echo        Download: https://nsis.sourceforge.io/Download
  exit /b 1
)

echo [NSIS] Installiere via winget ^(NSIS.NSIS^) ...
winget install -e --id NSIS.NSIS --source winget --accept-package-agreements --accept-source-agreements --disable-interactivity
if not %ERRORLEVEL%==0 exit /b 1

if exist "C:\Program Files (x86)\NSIS\makensis.exe" set "PATH=C:\Program Files (x86)\NSIS;%PATH%"
if exist "C:\Program Files\NSIS\makensis.exe" set "PATH=C:\Program Files\NSIS;%PATH%"

where makensis >nul 2>&1
if not %ERRORLEVEL%==0 (
  echo [FEHLER] NSIS installiert? Terminal neu oeffnen und build-release erneut starten.
  exit /b 1
)

:found
makensis /VERSION
exit /b 0
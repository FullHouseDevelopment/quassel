@echo off
setlocal EnableExtensions
cd /d "%~dp0\.."

REM Checks generated installer.nsi after build-release (ASCII only for cmd).

set "NSI="
if exist "target\release\nsis\x64\installer.nsi" set "NSI=target\release\nsis\x64\installer.nsi"
if not defined NSI if exist "apps\quassel-desktop\src-tauri\target\release\nsis\x64\installer.nsi" (
  set "NSI=apps\quassel-desktop\src-tauri\target\release\nsis\x64\installer.nsi"
)

if not defined NSI (
  echo [SKIP] installer.nsi not found - run build-release.bat first.
  exit /b 0
)

echo === verify-installer-nsis ===
echo File: %NSI%
echo.

set FAIL=0

findstr /i /c:"taskkill /F /T" "%NSI%" >nul 2>&1
if not errorlevel 1 (
  echo [FAIL] taskkill /F /T found in installer.nsi
  set FAIL=1
)

findstr /c:"!define INSTALLWEBVIEW2MODE \"embedBootstrapper\"" "%NSI%" >nul 2>&1
if errorlevel 1 (
  echo [FAIL] WebView2 mode is not embedBootstrapper
  set FAIL=1
) else (
  echo [OK] WebView2 embedBootstrapper
)

if "%FAIL%"=="1" (
  echo.
  echo Installer config check failed.
  exit /b 1
)

echo [OK] NSIS checks passed.
exit /b 0
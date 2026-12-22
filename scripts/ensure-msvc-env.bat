@echo off
REM Kein setlocal: vcvars64 PATH muss in der aufrufenden CMD-Session bleiben.

where link >nul 2>&1
if not errorlevel 1 exit /b 0

set "_VSINSTALL="

if exist "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" goto :found_bt_x86
if exist "C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" goto :found_bt
if exist "C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe" goto :try_vswhere
goto :no_msvc

:found_bt_x86
set "_VSINSTALL=C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools"
goto :have_install

:found_bt
set "_VSINSTALL=C:\Program Files\Microsoft Visual Studio\2022\BuildTools"
goto :have_install

:try_vswhere
for /f "usebackq delims=" %%I in (`"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe" -products * -latest -property installationPath`) do set "_VSINSTALL=%%I"
if defined _VSINSTALL goto :have_install
goto :no_msvc

:have_install
set "_VCVARS=%_VSINSTALL%\VC\Auxiliary\Build\vcvars64.bat"
if not exist "%_VCVARS%" goto :no_vcvars

echo [INFO] MSVC-Umgebung laden: %_VSINSTALL%
call "%_VCVARS%"
if errorlevel 1 exit /b 1

where link >nul 2>&1
if errorlevel 1 (
  echo [FEHLER] link.exe nach vcvars64 immer noch nicht im PATH.
  exit /b 1
)

exit /b 0

:no_msvc
echo [FEHLER] Keine MSVC C++ Build Tools gefunden.
echo.
echo 1. "Build Tools for Visual Studio" installieren
echo 2. Workload: "Desktopentwicklung mit C++" / "MSVC v143" + "Windows SDK"
echo    https://visualstudio.microsoft.com/visual-cpp-build-tools/
echo.
echo Optional Admin CMD: winget install Microsoft.VisualStudio.2022.BuildTools
exit /b 1

:no_vcvars
echo [FEHLER] vcvars64.bat nicht gefunden unter:
echo   %_VCVARS%
exit /b 1
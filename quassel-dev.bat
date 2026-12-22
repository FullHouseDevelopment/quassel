@echo off
setlocal EnableExtensions
cd /d "%~dp0"

title Quassel — Install && Dev

echo.
echo === Quassel (Monorepo) ===
echo Ordner: %CD%
echo.
echo [Wichtig] quassel-dev.bat startet nur Entwicklung ^(tauri dev^) — KEIN Windows-Installer.
echo           Installer fuer Freunde: scripts\build-release.bat
echo           Aktuelle App: apps\quassel-desktop  ^(NICHT legacy\quassel-0.2^)
echo.
echo [Hinweis] Norton o.ae. blockiert oft Rust/Tauri ^(link.exe, target\*.exe, Downloads^).
echo           Ausnahmen: dieser Repo-Ordner, %USERPROFILE%\.cargo, %USERPROFILE%\.rustup
echo           und ggf. MSVC unter "Program Files (x86)\Microsoft Visual Studio\2022\BuildTools"
echo           Norton: Einstellungen -^> Antivirus -^> Scans and Risks -^> Exclusions / Ausnahmen
echo.

where node >nul 2>&1
if errorlevel 1 (
  echo [FEHLER] Node.js nicht im PATH. Bitte Node ^>= 20 installieren ^(.nvmrc^).
  pause
  exit /b 1
)

where rustup >nul 2>&1
if errorlevel 1 (
  echo [FEHLER] rustup nicht im PATH. Bitte Rust von https://rustup.rs installieren.
  pause
  exit /b 1
)

echo [0/3] Rust-Toolchain ^(siehe rust-toolchain.toml^) ...
rustup show active-toolchain
rustup toolchain install 1.94.0
if errorlevel 1 (
  echo [FEHLER] Rust 1.94.0 konnte nicht installiert werden.
  pause
  exit /b 1
)

where cargo >nul 2>&1
if errorlevel 1 (
  echo [FEHLER] cargo nicht im PATH.
  pause
  exit /b 1
)

echo [MSVC] Pruefe C++-Linker ...
call "%~dp0scripts\ensure-msvc-env.bat"
if errorlevel 1 (
  pause
  exit /b 1
)

REM Firmen-Netz / TLS: vor dem Start setzen, z.B.:
REM   set NODE_OPTIONS=--use-system-ca
if not defined NODE_OPTIONS (
  if exist "%~dp0.npmrc.tls" (
    echo [INFO] Lade NODE_OPTIONS aus .npmrc.tls
    for /f "usebackq delims=" %%L in ("%~dp0.npmrc.tls") do set "%%L"
  )
)

echo [0b] Kurz-Check ^(Build + cargo check^) — optional bei Problemen: scripts\verify-dev.bat
echo [Icons] Aus logo.png ^(falls noch Tauri-Platzhalter sichtbar^) ...
call npm run tauri icon -w quassel-desktop -- "%CD%\logo.png"
if errorlevel 1 (
  echo [WARNUNG] tauri icon fehlgeschlagen — weiter mit vorhandenen icons/
)

echo [1/3] npm install ^(Workspaces + esbuild fuer Vite 8^) ...
call npm install
if errorlevel 1 (
  echo.
  echo [FEHLER] npm install fehlgeschlagen.
  echo          Bei Zertifikatsfehlern: NODE_OPTIONS=--use-system-ca setzen und erneut starten.
  pause
  exit /b 1
)

echo.
echo [2/3] Starte Quassel ^(tauri dev^) ...
echo       Beenden: Ctrl+C im Terminal ^(nicht nur Fenster schliessen, sonst bleibt Port 5173 belegt^)
echo.
call "%~dp0scripts\stop-quassel-desktop.bat"
call "%~dp0scripts\free-dev-port.bat" 5173
call npm run tauri:dev
set EXIT_CODE=%ERRORLEVEL%

if not "%EXIT_CODE%"=="0" (
  echo.
  echo [FEHLER] tauri:dev beendet mit Code %EXIT_CODE%
  pause
)

exit /b %EXIT_CODE%
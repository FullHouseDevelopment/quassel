@echo off
setlocal EnableExtensions
cd /d "%~dp0\.."

echo === Quassel verify-dev ===

call "%~dp0ensure-msvc-env.bat"
if errorlevel 1 exit /b 1

echo [1/3] npm run build (Frontend) ...
call npm run build -w quassel-desktop
if errorlevel 1 exit /b 1

echo [2/4] cargo test local-transcribe-core ...
cargo test -p local-transcribe-core
if errorlevel 1 exit /b 1

echo [3/4] cargo check quassel-desktop ...
cargo check -p quassel-desktop
if errorlevel 1 exit /b 1

echo [4/4] OK — jetzt quassel-dev.bat oder npm run tauri:dev
exit /b 0
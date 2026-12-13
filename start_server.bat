@echo off
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%LOCALAPPDATA%\Programs\nodejs;%PATH%"
echo ============================================
echo   Stellaria Server (Rust)
echo   Admin panel: http://127.0.0.1:8765/admin
echo   Default login: admin / stellaria
echo ============================================
if exist "%~dp0target\release\stellaria-backend.exe" goto run
echo Building stellaria-backend (Rust Release)...
cargo build --release -p stellaria-backend
if errorlevel 1 goto fail
:run
"%~dp0target\release\stellaria-backend.exe"
pause
exit /b 0
:fail
echo Build failed!
pause
exit /b 1

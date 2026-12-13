@echo off
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%LOCALAPPDATA%\Programs\nodejs;%PATH%"
if not exist "%~dp0target\release\stellaria-launcher.exe" goto build
if not exist "%~dp0target\release\stellaria-backend.exe" goto build
goto run
:build
echo Building Stellaria Launcher and Backend (Rust Release)...
cargo build --release --workspace
if errorlevel 1 goto fail
:run
start "" "%~dp0target\release\stellaria-launcher.exe"
exit /b 0
:fail
echo Build failed!
pause
exit /b 1

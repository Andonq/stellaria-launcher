@echo off
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%LOCALAPPDATA%\Programs\nodejs;%PATH%"
where npm >nul 2>&1
if errorlevel 1 goto rust_build
echo Generating Stellaria icons (TypeScript)...
call npm run icons
if errorlevel 1 goto fail
echo Building TypeScript UI and Admin UI...
call npm run build
if errorlevel 1 goto fail
:rust_build
echo Building Rust workspace (Release)...
cargo build --release --workspace
if errorlevel 1 goto fail
if not exist "%~dp0dist" mkdir "%~dp0dist"
copy /Y "%~dp0target\release\stellaria-launcher.exe" "%~dp0dist\Stellaria.exe" >nul
copy /Y "%~dp0target\release\stellaria-backend.exe" "%~dp0dist\stellaria-backend.exe" >nul
if not exist "%~dp0dist\ui" mkdir "%~dp0dist\ui"
xcopy /E /I /Y "%~dp0launcher\ui" "%~dp0dist\ui" >nul
if not exist "%~dp0dist\admin_ui" mkdir "%~dp0dist\admin_ui"
xcopy /E /I /Y "%~dp0backend-rs\admin_ui" "%~dp0dist\admin_ui" >nul
echo Done! Output in dist\Stellaria.exe and dist\stellaria-backend.exe
pause
exit /b 0
:fail
echo Build failed!
pause
exit /b 1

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
copy /Y "%~dp0target\release\stellaria-loader.exe" "%~dp0dist\StellariaLoader.exe" >nul
copy /Y "%~dp0target\release\stellaria-launcher.exe" "%~dp0dist\StellariaLauncher.exe" >nul
copy /Y "%~dp0target\release\stellaria-backend.exe" "%~dp0dist\StellariaServer.exe" >nul
if exist "%~dp0dist\ui" rmdir /s /q "%~dp0dist\ui"
xcopy /E /I /Y "%~dp0launcher\ui" "%~dp0dist\ui" >nul
powershell -NoProfile -Command "Compress-Archive -Path '%~dp0dist\StellariaLauncher.exe','%~dp0dist\ui' -DestinationPath '%~dp0dist\StellariaLauncher-win64.zip' -Force"
if errorlevel 1 goto fail
echo Done! Output in dist\StellariaLoader.exe and dist\StellariaLauncher-win64.zip
pause
exit /b 0
:fail
echo Build failed!
pause
exit /b 1
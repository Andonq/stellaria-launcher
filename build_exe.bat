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
echo Building Stellaria Launcher and Loader (Release)...
REM Отдельные вызовы cargo для каждого пакета. Совместный
REM "-p stellaria-launcher -p stellaria-loader" объединяет фичи и включает
REM embed-resources у лоадера: его winres-директивы конфликтуют с
REM resource.lib лаунчера (CVT1100/LNK1123). Раздельная сборка это исключает.
cargo build --release -p stellaria-launcher
if errorlevel 1 goto fail
cargo build --release -p stellaria-loader
if errorlevel 1 goto fail
echo Building Stellaria Backend (Release, optional)...
REM Сервер деплоится на VPS отдельно (не через GitHub Releases), поэтому
REM его сборка оптимальна: ошибка здесь не считается фатальной.
cargo build --release -p stellaria-backend
if not exist "%~dp0dist" mkdir "%~dp0dist"
if not exist "%~dp0target\release\stellaria-loader.exe" goto fail_missing
if not exist "%~dp0target\release\stellaria-launcher.exe" goto fail_missing
copy /Y "%~dp0target\release\stellaria-loader.exe" "%~dp0dist\StellariaLoader.exe" >nul
copy /Y "%~dp0target\release\stellaria-launcher.exe" "%~dp0dist\StellariaLauncher.exe" >nul
if not exist "%~dp0target\release\stellaria-backend.exe" goto skip_backend
copy /Y "%~dp0target\release\stellaria-backend.exe" "%~dp0dist\StellariaServer.exe" >nul
goto pack_zip
:skip_backend
echo NOTE: stellaria-backend.exe not found - skipping StellariaServer.exe.
:pack_zip
if exist "%~dp0dist\ui" rmdir /s /q "%~dp0dist\ui"
xcopy /E /I /Y "%~dp0launcher\ui" "%~dp0dist\ui" >nul
powershell -NoProfile -Command "Compress-Archive -Path '%~dp0dist\StellariaLauncher.exe','%~dp0dist\ui' -DestinationPath '%~dp0dist\StellariaLauncher-win64.zip' -Force"
if errorlevel 1 goto fail
echo Done! Output in dist\StellariaLoader.exe and dist\StellariaLauncher-win64.zip
echo Release assets: StellariaLauncher-win64.zip + StellariaLoader.exe
pause
exit /b 0
:fail_missing
echo ERROR: required Rust binaries were not produced (see cargo output above).
pause
exit /b 1
:fail
echo Build failed!
pause
exit /b 1
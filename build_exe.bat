@echo off
chcp 65001 >nul
cd /d "%~dp0"
where npm >nul 2>&1
if %errorlevel%==0 (
    echo Генерация иконки Stellaria ^(TypeScript^)...
    call npm run icons
    echo Сборка TypeScript + React UI и Admin UI...
    call npm run build
    if errorlevel 1 (
        echo Ошибка сборки фронтенда!
        pause
        exit /b 1
    )
)
echo Сборка Rust Workspace ^(stellaria-launcher + stellaria-backend^)...
cargo build --release --workspace
if errorlevel 1 (
    echo Ошибка сборки Rust-лаунчера/бэкенда!
    pause
    exit /b 1
)
if not exist "dist" mkdir "dist"
copy /Y "target\release\stellaria-launcher.exe" "dist\Stellaria.exe" >nul
copy /Y "target\release\stellaria-backend.exe" "dist\stellaria-backend.exe" >nul
if not exist "dist\ui" mkdir "dist\ui"
xcopy /E /I /Y "launcher\ui" "dist\ui" >nul
if not exist "dist\admin_ui" mkdir "dist\admin_ui"
xcopy /E /I /Y "backend-rs\admin_ui" "dist\admin_ui" >nul
echo Готово! Файлы находятся в папке dist\Stellaria.exe и dist\stellaria-backend.exe
pause

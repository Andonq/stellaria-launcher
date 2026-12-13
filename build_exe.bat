@echo off
chcp 65001 >nul
cd /d "%~dp0"
where npm >nul 2>&1
if %errorlevel%==0 (
    echo Сборка TypeScript + React UI...
    call npm run build
    if errorlevel 1 (
        echo Ошибка сборки фронтенда!
        pause
        exit /b 1
    )
)
echo Генерация иконки Stellaria...
if exist ".venv\Scripts\python.exe" (
    .\.venv\Scripts\python.exe launcher-rs\tools\make_icon.py
) else (
    python launcher-rs\tools\make_icon.py
)
echo Сборка Stellaria.exe (Rust Release)...
cargo build --release --manifest-path "launcher-rs\Cargo.toml"
if errorlevel 1 (
    echo Ошибка сборки Rust-лаунчера!
    pause
    exit /b 1
)
if not exist "dist" mkdir "dist"
copy /Y "launcher-rs\target\release\stellaria-launcher.exe" "dist\Stellaria.exe" >nul
if not exist "dist\ui" mkdir "dist\ui"
xcopy /E /I /Y "launcher\ui" "dist\ui" >nul
echo Готово! Файл находится в папке dist\Stellaria.exe (вместе с dist\ui)
pause

@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo ============================================
echo   Stellaria Server (Rust)
echo   Админка: http://127.0.0.1:8765/admin
echo   Логин: admin / Пароль: stellaria
echo ============================================
if not exist "target\release\stellaria-backend.exe" (
    echo Сборка stellaria-backend ^(Rust Release^)...
    cargo build --release -p stellaria-backend
    if errorlevel 1 (
        echo Ошибка сборки Rust-бэкенда!
        pause
        exit /b 1
    )
)
"target\release\stellaria-backend.exe"
pause

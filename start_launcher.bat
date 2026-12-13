@echo off
chcp 65001 >nul
cd /d "%~dp0"
if not exist "target\release\stellaria-launcher.exe" (
    echo Сборка Stellaria Launcher и Server ^(Rust Release^)...
    cargo build --release --workspace
    if errorlevel 1 (
        echo Ошибка сборки!
        pause
        exit /b 1
    )
)
if not exist "target\release\stellaria-backend.exe" (
    echo Сборка stellaria-backend ^(Rust Release^)...
    cargo build --release -p stellaria-backend
)
start "" "target\release\stellaria-launcher.exe"

@echo off
chcp 65001 >nul
cd /d "%~dp0"
if not exist "launcher-rs\target\release\stellaria-launcher.exe" (
    echo Сборка Stellaria Launcher (Rust)...
    cargo build --release --manifest-path "launcher-rs\Cargo.toml"
)
start "" "launcher-rs\target\release\stellaria-launcher.exe"

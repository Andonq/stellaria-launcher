@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo ============================================
echo   Stellaria Server
echo   Админка: http://127.0.0.1:8765/admin
echo   Логин: admin / Пароль: stellaria
echo ============================================
.\.venv\Scripts\python.exe -m uvicorn server.main:app --host 0.0.0.0 --port 8765
pause

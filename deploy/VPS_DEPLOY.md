# Запуск Stellaria Server на Linux VPS (Ubuntu 22.04 / 24.04)

`stellaria-backend` написан на Rust и потребляет всего ~20–40 МБ ОЗУ — подойдёт любой минимальный VPS (1 vCPU, 512 МБ–1 ГБ RAM, 10–20 ГБ SSD).

## Вариант 1 — через Docker Compose (проще всего)

```bash
# 1. Установить Docker (если ещё не установлен)
curl -fsSL https://get.docker.com | sh

# 2. Скачать репозиторий
git clone https://github.com/Andonq/stellaria-launcher.git
cd stellaria-launcher

# 3. Отредактировать STELLARIA_PUBLIC_URL и STELLARIA_ADMIN_PASS
nano docker-compose.yml

# 4. Запустить сервер в фоне
docker compose up -d --build
```

Откройте порт `8765` в фаерволе:
```bash
sudo ufw allow 8765/tcp
```

После запуска админка будет доступна по адресу: `http://<ВАШ_IP>:8765/admin`.

## Вариант 2 — без сборки на VPS (готовый бинарник с GitHub Releases)

Если на VPS мало ОЗУ (512 МБ), скачайте готовый `stellaria-backend-linux-x64` из GitHub Releases:

```bash
mkdir -p /opt/stellaria/data
curl -L https://github.com/Andonq/stellaria-launcher/releases/latest/download/stellaria-backend-linux-x64 \
  -o /opt/stellaria/stellaria-backend
chmod +x /opt/stellaria/stellaria-backend
```

Создайте systemd-сервис `/etc/systemd/system/stellaria.service`:

```ini
[Unit]
Description=Stellaria Launcher Backend
After=network.target

[Service]
WorkingDirectory=/opt/stellaria
Environment=STELLARIA_HOST=0.0.0.0
Environment=STELLARIA_PORT=8765
Environment=STELLARIA_SERVER_DATA_DIR=/opt/stellaria/data
Environment=STELLARIA_PUBLIC_URL=http://YOUR_VPS_IP:8765
Environment=STELLARIA_ADMIN_USER=admin
Environment=STELLARIA_ADMIN_PASS=CHANGE_ME_STRONG_PASSWORD
ExecStart=/opt/stellaria/stellaria-backend
Restart=always
RestartSec=3

[Install]
WantedBy=multi-user.target
```

Включите автозапуск:
```bash
sudo systemctl daemon-reload
sudo systemctl enable --now stellaria
sudo systemctl status stellaria
```

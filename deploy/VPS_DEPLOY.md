# Запуск Stellaria Server на VPS (`34.118.26.53`)

## Установка в 1 команду (Ubuntu / Debian)

Подключитесь к VPS по SSH (`34.118.26.53`) и выполните:

```bash
curl -fsSL https://raw.githubusercontent.com/Andonq/stellaria-launcher/main/deploy/install_vps.sh | sudo bash
```

Скрипт сам добавит swap (если на сервере мало ОЗУ), установит Docker, скачает репозиторий в `/opt/stellaria`, сгенерирует случайный пароль для админки (сохранит в `/opt/stellaria/.env`) и запустит контейнер `stellaria-server` на порту `8765`.

> **Важно для Google Cloud (`34.118.26.53`):** откройте входящий TCP-порт **`8765`** в консоли Google Cloud:  
> **VPC network → Firewall → Create firewall rule** (Targets: `All instances in the network`, Source IPv4 ranges: `0.0.0.0/0`, Protocols and ports: `TCP: 8765`).

После запуска веб-админка откроется по адресу: `http://34.118.26.53:8765/admin` (пароль скрипт выведет прямо в терминал).

---

## Обновление сервера до новой версии

```bash
cd /opt/stellaria && sudo git pull && sudo docker compose up -d --build
```

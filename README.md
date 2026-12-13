# Stellaria Launcher

Единый лаунчер Minecraft и серверная платформа для друзей (**100% Rust + TypeScript**, движок 3D-персонажа `mine3d`, 0% Python):
- **Автообновляемый лоадер `StellariaLoader.exe`**: игроки скачивают один файл — он сам проверяет обновления на GitHub Releases, сверяет SHA-256, докачивает свежий `StellariaLauncher.exe` и запускает его.
- **Сборки в один клик**: загрузка сборок (ZIP, `.mrpack`, CurseForge `.zip`, Modrinth API или отдельные моды/конфиги) через веб-админку — друзья просто нажимают **«Играть»**.
- **Инкрементальная синхронизация**: обновляются только изменившиеся моды и конфиги (по SHA-256), а сохранения (`saves/`), настройки (`options.txt`) и скриншоты игроков никогда не затираются.
- **Авто-Java и загрузчики**: лаунчер сам скачивает нужную Java (8 / 17 / 21 от Adoptium Temurin), Minecraft и Fabric / Forge / NeoForge / Vanilla.
- **Авторизация Ely.by и 3D-скины**: вход и регистрация через Ely.by (с автозагрузкой скина, плаща и `slim`-модели в 3D-сцену и `authlib-injector`) или локальные аккаунты Stellaria.
- **Встроенная локальная игра без VPN**: WebSocket-реле сервера (`backend-rs`) + автообнаружение LAN-порта для любых версий Minecraft.

---

## Скачать для игроков

Скачайте **`StellariaLoader.exe`** со страницы [GitHub Releases](https://github.com/Andonq/stellaria-launcher/releases/latest):  
https://github.com/Andonq/stellaria-launcher/releases/latest/download/StellariaLoader.exe

Лоадер уже настроен на публичный сервер **`http://34.118.26.53:8765`** и автоматически установит актуальную версию лаунчера в `%APPDATA%\Stellaria\bin\`.

---

## Развёртывание сервера на VPS

Готовая инструкция в 1 команду описана в [`deploy/VPS_DEPLOY.md`](deploy/VPS_DEPLOY.md).

---

## Сборка для разработчиков

```powershell
npm install
npm run icons
npm run build
cargo test --workspace
cargo build --release --workspace
```

Или запустите [`build_exe.bat`](build_exe.bat) — готовые `StellariaLoader.exe`, `StellariaLauncher.exe` и `StellariaServer.exe` появятся в `dist\`.

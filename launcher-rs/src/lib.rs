//! Stellaria Launcher (Rust rewrite of the Python launcher).
//!
//! Модули:
//! - [`config`] — конфиг лаунчера и пути данных (аналог `launcher/config.py`);
//! - [`errors`] — ошибки лаунчера (аналог `exceptions.py` + `ApiError`);
//! - [`http`] — общий [`reqwest::Client`] для всех модулей;
//! - [`api_client`] — HTTP-клиент к серверу Stellaria (аналог `api_client.py`);
//! - [`java_manager`] — поиск/скачивание Java (аналог `java_manager.py`);
//! - [`mc_engine`] — движок Minecraft (типы `version.json`, установка, запуск);
//! - [`skin_catalog`] — процедурные PNG скинов/плащей + lookup по никнейму;
//! - [`lan_tunnel`] — WS-релей туннели LAN-мира (хост/гость) + multicast-бродкаст;
//! - [`server`] — локальный axum-сервер, отдающий UI и проксирующий API.

pub mod api_client;
pub mod config;
pub mod errors;
pub mod http;
pub mod java_manager;
pub mod lan_tunnel;
pub mod mc_engine;
pub mod server;
pub mod skin_catalog;
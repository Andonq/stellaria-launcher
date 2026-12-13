//! Общий HTTP-клиент (`reqwest::Client`) для всего лаунчера.
//!
//! Единый ленивый клиент переиспользуется [`crate::java_manager`],
//! [`crate::mc_engine`] и другими модулями, чтобы не плодить соединения
//! и не пере-инициализировать TLS-бэкенд на каждый вызов.

use std::sync::OnceLock;

/// Глобальный клиент. Инициализируется один раз при первом обращении.
static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

/// Вернуть общий [`reqwest::Client`].
///
/// Базовый таймаут **не** задаётся: отдельным сценариям (скачивание Java,
/// файлов сборок, ассетов) нужны свои таймауты, поэтому клиент создаётся
/// без дефолтного `timeout`.
pub fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("stellaria-launcher/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}
//! Ошибки лаунчера.
//!
//! Зеркало `minecraft_launcher_lib/exceptions.py` и `ApiError` из
//! `launcher/api_client.py`.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Аналог `FileOutsideMinecraftDirectory`.
    #[error("The file {path} is outside the Minecraft directory {directory}")]
    FileOutsideMinecraftDirectory {
        path: PathBuf,
        directory: PathBuf,
    },

    /// Аналог `InvalidChecksum(url, path, expected_sha1, actual_sha1)`.
    #[error("Checksum of the file {path} (downloaded from {url}) does not match: expected {expected}, got {actual}")]
    InvalidChecksum {
        url: String,
        path: PathBuf,
        expected: String,
        actual: String,
    },

    /// Аналог `VersionNotFound(version)`.
    #[error("Version {0} was not found")]
    VersionNotFound(String),

    /// Аналог `PlatformNotSupported`.
    #[error("This platform is not supported")]
    PlatformNotSupported,

    /// Аналог `UnsupportedVersion(version)`.
    #[error("Version {0} is not supported")]
    UnsupportedVersion(String),

    /// Аналог `ApiError(message, status_code)` из `api_client.py`.
    #[error("{message} (HTTP {status_code})")]
    Api { message: String, status_code: u16 },

    /// Программа-инсталлятор завершилась с ошибкой (аналог `CalledProcessError`).
    #[error("Command failed: {command}{details}")]
    Process { command: String, details: String },

    /// Ошибка загрузки файла (используется [`crate::mc_engine`]).
    #[error("Download error: {0}")]
    Download(String),

    /// Внутренняя несогласованность данных/конфигурации.
    #[error("Configuration error: {0}")]
    Config(String),

    /// Ошибка разбора JSON-документа.
    #[error("JSON parse error: {0}")]
    JsonParse(String),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("{0}")]
    Msg(String),
}

impl Error {
    pub fn msg(message: impl Into<String>) -> Self {
        Error::Msg(message.into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Псевдоним, под которым [`Error`] импортируется в модулях [`crate::mc_engine`].
pub type StellariaError = Error;
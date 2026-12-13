//! Типы движка Minecraft.
//!
//! Зеркало `minecraft_launcher_lib/types.py`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Колбэк установки/прогресса (зеркало `CallbackDict`).
///
/// В Python это был словарь вызываемых объектов. В Rust — структура из
/// опциональных `Arc`-замыканий, чтобы её можно было делить между потоками
/// и она оставалась `Send + Sync`. Пустые колбэки — no-op.
#[derive(Clone, Default)]
pub struct Callback {
    set_status: Option<Arc<dyn Fn(&str) + Send + Sync>>,
    set_progress: Option<Arc<dyn Fn(i64) + Send + Sync>>,
    set_max: Option<Arc<dyn Fn(i64) + Send + Sync>>,
}

impl Callback {
    /// Создать пустой колбэк (все вызовы — no-op).
    pub fn new() -> Self {
        Self::default()
    }

    /// Установить колбэк статуса (`setStatus`).
    pub fn with_status(mut self, f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.set_status = Some(Arc::new(f));
        self
    }

    /// Установить колбэк прогресса (`setProgress`).
    pub fn with_progress(mut self, f: impl Fn(i64) + Send + Sync + 'static) -> Self {
        self.set_progress = Some(Arc::new(f));
        self
    }

    /// Установить колбэк максимума (`setMax`).
    pub fn with_max(mut self, f: impl Fn(i64) + Send + Sync + 'static) -> Self {
        self.set_max = Some(Arc::new(f));
        self
    }

    /// Вызвать `setStatus`, если он задан.
    pub fn status(&self, text: &str) {
        if let Some(f) = &self.set_status {
            f(text);
        }
    }

    /// Вызвать `setProgress`, если он задан.
    pub fn progress(&self, value: i64) {
        if let Some(f) = &self.set_progress {
            f(value);
        }
    }

    /// Вызвать `setMax`, если он задан.
    pub fn max(&self, value: i64) {
        if let Some(f) = &self.set_max {
            f(value);
        }
    }
}

/// Параметры запуска Minecraft (зеркало `MinecraftOptions`).
///
/// Сериализуется/десериализуется в том же camelCase-формате, что и словарь
/// Python, поэтому его можно передавать через JSON без изменений.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MinecraftOptions {
    pub username: String,
    pub uuid: String,
    pub token: String,
    pub executable_path: Option<std::path::PathBuf>,
    pub default_executable_path: Option<std::path::PathBuf>,
    pub jvm_arguments: Vec<String>,
    pub launcher_name: Option<String>,
    pub launcher_version: Option<String>,
    pub game_directory: Option<std::path::PathBuf>,
    pub demo: bool,
    pub custom_resolution: bool,
    pub resolution_width: Option<String>,
    pub resolution_height: Option<String>,
    pub server: Option<String>,
    pub port: Option<String>,
    pub natives_directory: Option<std::path::PathBuf>,
    pub enable_logging_config: bool,
    pub disable_multiplayer: bool,
    pub disable_chat: bool,
    pub quick_play_path: Option<String>,
    pub quick_play_singleplayer: Option<String>,
    pub quick_play_multiplayer: Option<String>,
    pub quick_play_realms: Option<String>,
}

/// Последние релизы/снапшоты (зеркало `LatestMinecraftVersions`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatestMinecraftVersions {
    pub release: String,
    pub snapshot: String,
}

/// Информация об одной версии из манифеста версий (зеркало `MinecraftVersionInfo`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinecraftVersionInfo {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
    #[serde(rename = "complianceLevel")]
    pub compliance_level: i64,
}

/// Версия Minecraft для Fabric (зеркало `FabricMinecraftVersion`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricMinecraftVersion {
    pub version: String,
    pub stable: bool,
}

/// Загрузчик Fabric (зеркало `FabricLoader`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricLoader {
    pub separator: String,
    pub build: i64,
    pub maven: String,
    pub version: String,
    pub stable: bool,
}

/// Версия Minecraft для Quilt (зеркало `QuiltMinecraftVersion`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuiltMinecraftVersion {
    pub version: String,
    pub stable: bool,
}

/// Загрузчик Quilt (зеркало `QuiltLoader`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuiltLoader {
    pub separator: String,
    pub build: i64,
    pub maven: String,
    pub version: String,
}

/// Информация о JVM-рантайме (зеркало `JvmRuntimeInformation`).
///
/// Отклонение от Python: `released` хранится как ISO-строка, а не `datetime`,
/// поскольку в зависимостях нет `chrono`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JvmRuntimeInformation {
    pub name: String,
    pub released: String,
}

/// Информация о рантайме, используемом версией (зеркало `VersionRuntimeInformation`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionRuntimeInformation {
    pub name: String,
    #[serde(rename = "javaMajorVersion")]
    pub java_major_version: i64,
}
//! Конфиг лаунчера и пути данных (аналог launcher/config.py).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

fn data_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("STELLARIA_LAUNCHER_DATA_DIR") {
        if !env_dir.is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    if let Ok(env_dir) = std::env::var("STELLARIA_DATA_DIR") {
        if !env_dir.is_empty() {
            return PathBuf::from(env_dir);
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("Stellaria");
    }
    dirs::home_dir()
        .map(|h| h.join(".stellaria"))
        .unwrap_or_else(|| PathBuf::from(".stellaria"))
}

pub fn get_data_dir() -> PathBuf {
    data_dir()
}

pub fn get_instances_dir() -> PathBuf {
    let d = data_dir().join("instances");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn get_runtimes_dir() -> PathBuf {
    let d = data_dir().join("runtimes");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn get_tools_dir() -> PathBuf {
    let d = data_dir().join("tools");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn get_cache_dir() -> PathBuf {
    let d = data_dir().join("cache");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn config_path() -> PathBuf {
    let d = data_dir();
    let _ = std::fs::create_dir_all(&d);
    d.join("config.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthData {
    pub access_token: String,
    pub client_token: String,
    pub user: serde_json::Value,
}

impl Default for AuthData {
    fn default() -> Self {
        Self {
            access_token: String::new(),
            client_token: String::new(),
            user: serde_json::Value::Null,
        }
    }
}

impl AuthData {
    pub fn is_empty(&self) -> bool {
        self.access_token.is_empty() && self.client_token.is_empty() && self.user.is_null()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub server_url: String,
    pub ram_mb: u32,
    pub jvm_args: String,
    pub auto_lan_share: bool,
    pub lan_broadcast: bool,
    pub java_override: String,
    pub auth: AuthData,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            server_url: "http://127.0.0.1:8765".to_string(),
            ram_mb: 4096,
            jvm_args: String::new(),
            auto_lan_share: false,
            lan_broadcast: true,
            java_override: String::new(),
            auth: AuthData::default(),
        }
    }
}

pub fn load_config() -> LauncherConfig {
    let path = config_path();
    let mut cfg = LauncherConfig::default();
    if path.exists() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(data) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(v) = data.get("server_url").and_then(|v| v.as_str()) {
                    cfg.server_url = v.trim_end_matches('/').to_string();
                }
                if let Some(v) = data.get("ram_mb").and_then(|v| v.as_u64()) {
                    cfg.ram_mb = v as u32;
                }
                if let Some(v) = data.get("jvm_args").and_then(|v| v.as_str()) {
                    cfg.jvm_args = v.to_string();
                }
                if let Some(v) = data.get("auto_lan_share").and_then(|v| v.as_bool()) {
                    cfg.auto_lan_share = v;
                }
                if let Some(v) = data.get("lan_broadcast").and_then(|v| v.as_bool()) {
                    cfg.lan_broadcast = v;
                }
                if let Some(v) = data.get("java_override").and_then(|v| v.as_str()) {
                    cfg.java_override = v.to_string();
                }
                if let Some(v) = data.get("auth") {
                    cfg.auth = serde_json::from_value(v.clone()).unwrap_or_default();
                }
            }
        }
    } else {
        save_config(&cfg);
    }
    cfg
}

pub fn save_config(cfg: &LauncherConfig) {
    let path = config_path();
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(path, json);
    }
}
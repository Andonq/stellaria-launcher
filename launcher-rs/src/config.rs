//! Конфиг лаунчера, .env-загрузка и пути данных.

use std::path::PathBuf;
use std::sync::Once;

use serde::{Deserialize, Serialize};

pub const PUBLIC_DEFAULT_SERVER_URL: &str = "http://34.118.26.53:8765";
pub const DEFAULT_ELY_CLIENT_ID: &str = "YOUR_ELY_BY_CLIENT_ID";
pub const DEFAULT_ELY_CLIENT_SECRET: &str = "YOUR_ELY_BY_CLIENT_SECRET";
pub const DEFAULT_ELY_REDIRECT_URI: &str = "http://127.0.0.1:18765/api/auth/ely/callback";

static DOTENV_ONCE: Once = Once::new();

/// Однократно подхватывает переменные окружения из `.env` (рядом с exe или в CWD),
/// не перезаписывая уже заданные в процессе env-переменные.
pub fn ensure_dotenv_loaded() {
    DOTENV_ONCE.call_once(|| {
        let mut candidates = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join(".env"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join(".env"));
            }
        }
        for path in candidates {
            if let Ok(text) = std::fs::read_to_string(&path) {
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    let Some((k, v)) = trimmed.split_once('=') else {
                        continue;
                    };
                    let key = k.trim();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    if !key.is_empty() && std::env::var_os(key).is_none() {
                        std::env::set_var(key, val);
                    }
                }
            }
        }
    });
}

fn data_dir() -> PathBuf {
    ensure_dotenv_loaded();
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
    pub provider: String,
    pub access_token: String,
    pub refresh_token: String,
    pub client_token: String,
    pub user: serde_json::Value,
}

impl Default for AuthData {
    fn default() -> Self {
        Self {
            provider: String::new(),
            access_token: String::new(),
            refresh_token: String::new(),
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
#[serde(default)]
pub struct LauncherConfig {
    pub server_url: String,
    pub ram_mb: u32,
    pub jvm_args: String,
    pub auto_lan_share: bool,
    pub lan_broadcast: bool,
    pub java_override: String,
    pub ely_client_id: String,
    pub ely_client_secret: String,
    pub ely_redirect_uri: String,
    pub auth: AuthData,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        let default_url = option_env!("STELLARIA_DEFAULT_SERVER_URL")
            .unwrap_or(PUBLIC_DEFAULT_SERVER_URL)
            .trim()
            .trim_end_matches('/')
            .to_string();
        Self {
            server_url: if default_url.is_empty() {
                PUBLIC_DEFAULT_SERVER_URL.to_string()
            } else {
                default_url
            },
            ram_mb: 4096,
            jvm_args: String::new(),
            auto_lan_share: false,
            lan_broadcast: true,
            java_override: String::new(),
            ely_client_id: DEFAULT_ELY_CLIENT_ID.to_string(),
            ely_client_secret: DEFAULT_ELY_CLIENT_SECRET.to_string(),
            ely_redirect_uri: DEFAULT_ELY_REDIRECT_URI.to_string(),
            auth: AuthData::default(),
        }
    }
}

impl LauncherConfig {
    pub fn effective_ely_client_id(&self) -> String {
        ensure_dotenv_loaded();
        std::env::var("ELY_CLIENT_ID")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty() && v != DEFAULT_ELY_CLIENT_ID)
            .unwrap_or_else(|| self.ely_client_id.trim().to_string())
    }

    pub fn effective_ely_client_secret(&self) -> String {
        ensure_dotenv_loaded();
        std::env::var("ELY_CLIENT_SECRET")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty() && v != DEFAULT_ELY_CLIENT_SECRET)
            .unwrap_or_else(|| self.ely_client_secret.trim().to_string())
    }

    pub fn effective_ely_redirect_uri(&self) -> String {
        self.effective_ely_redirect_uri_for_port(18765)
    }

    pub fn effective_ely_redirect_uri_for_port(&self, port: u16) -> String {
        ensure_dotenv_loaded();
        std::env::var("ELY_REDIRECT_URI")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                let u = self.ely_redirect_uri.trim();
                if !u.is_empty() && u != DEFAULT_ELY_REDIRECT_URI {
                    u.to_string()
                } else {
                    format!("http://127.0.0.1:{port}/api/auth/ely/callback")
                }
            })
    }

    pub fn is_ely_configured(&self) -> bool {
        let cid = self.effective_ely_client_id();
        !cid.is_empty() && cid != DEFAULT_ELY_CLIENT_ID
    }
}

pub fn load_config() -> LauncherConfig {
    ensure_dotenv_loaded();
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
                if let Some(v) = data.get("ely_client_id").and_then(|v| v.as_str()) {
                    cfg.ely_client_id = v.to_string();
                }
                if let Some(v) = data.get("ely_client_secret").and_then(|v| v.as_str()) {
                    cfg.ely_client_secret = v.to_string();
                }
                if let Some(v) = data.get("ely_redirect_uri").and_then(|v| v.as_str()) {
                    cfg.ely_redirect_uri = v.to_string();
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

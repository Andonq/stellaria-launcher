use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Порт server/config.py: данные берутся из data/config.json с переопределением из env.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub public_url: String,
    pub admin_user: String,
    pub admin_pass: String,
    pub require_invite: bool,
    pub server_name: String,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "0.0.0.0".to_string(),
            port: 8765,
            public_url: "http://127.0.0.1:8765".to_string(),
            admin_user: "admin".to_string(),
            admin_pass: "stellaria".to_string(),
            require_invite: true,
            server_name: "Stellaria".to_string(),
        }
    }
}

fn env_raw(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

pub fn get_data_dir() -> PathBuf {
    if let Some(dir) =
        env_nonempty("STELLARIA_SERVER_DATA_DIR").or_else(|| env_nonempty("STELLARIA_DATA_DIR"))
    {
        return PathBuf::from(dir);
    }
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.clone());
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent().map(PathBuf::from);
        for _ in 0..4 {
            if let Some(dir) = cur {
                candidates.push(dir.clone());
                cur = dir.parent().map(PathBuf::from);
            }
        }
    }
    for base in &candidates {
        let server_data = base.join("server").join("data");
        if server_data.join("stellaria.db").is_file() || server_data.is_dir() {
            return server_data;
        }
        let local_data = base.join("data");
        if local_data.join("stellaria.db").is_file() {
            return local_data;
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("server")
        .join("data")
}

pub fn get_textures_dir() -> PathBuf {
    get_data_dir().join("textures")
}

pub fn get_modpacks_dir() -> PathBuf {
    get_data_dir().join("modpacks")
}

pub fn get_config_path() -> PathBuf {
    get_data_dir().join("config.json")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(get_data_dir())?;
    std::fs::create_dir_all(get_textures_dir())?;
    std::fs::create_dir_all(get_modpacks_dir())?;
    Ok(())
}

pub fn load_config() -> ServerConfig {
    let _ = ensure_dirs();
    let cfg_path = get_config_path();
    let data: serde_json::Value = std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let get = |key: &str| data.get(key).cloned().unwrap_or(serde_json::Value::Null);

    let cfg = ServerConfig {
        host: env_raw("STELLARIA_HOST")
            .or_else(|| get("host").as_str().map(String::from))
            .unwrap_or_else(|| "0.0.0.0".to_string()),
        port: env_raw("STELLARIA_PORT")
            .and_then(|v| v.parse().ok())
            .or_else(|| get("port").as_u64().and_then(|v| u16::try_from(v).ok()))
            .unwrap_or(8765),
        public_url: env_raw("STELLARIA_PUBLIC_URL")
            .or_else(|| get("public_url").as_str().map(String::from))
            .unwrap_or_else(|| "http://127.0.0.1:8765".to_string())
            .trim_end_matches('/')
            .to_string(),
        admin_user: env_raw("STELLARIA_ADMIN_USER")
            .or_else(|| get("admin_user").as_str().map(String::from))
            .unwrap_or_else(|| "admin".to_string()),
        admin_pass: env_raw("STELLARIA_ADMIN_PASS")
            .or_else(|| get("admin_pass").as_str().map(String::from))
            .unwrap_or_else(|| "stellaria".to_string()),
        require_invite: get("require_invite").as_bool().unwrap_or(true),
        server_name: get("server_name")
            .as_str()
            .unwrap_or("Stellaria")
            .to_string(),
    };
    if !cfg_path.exists() {
        let _ = save_config(&cfg);
    }
    cfg
}

pub fn save_config(cfg: &ServerConfig) -> std::io::Result<()> {
    ensure_dirs()?;
    std::fs::write(
        get_config_path(),
        serde_json::to_string_pretty(cfg).unwrap_or_default(),
    )
}
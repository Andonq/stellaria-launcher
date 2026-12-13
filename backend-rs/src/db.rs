pub mod rows;
pub mod schema;
pub mod seed;

pub use rows::{row_to_json, get_curseforge_api_key, get_setting, set_setting, ModpackRow, UserRow};
pub use schema::init_db;

use std::path::Path;

use parking_lot::Mutex;
use rusqlite::Connection;
use uuid::Uuid;

use crate::error::ApiError;

/// Один общий на весь сервер connection (как в Python: RLock + sqlite3.connect(timeout=30)).
pub struct Db(pub Mutex<Connection>);

impl Db {
    pub fn with<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&Connection) -> R,
    {
        f(&self.0.lock())
    }
}

pub fn open_connection(data_dir: &Path) -> anyhow::Result<Connection> {
    let conn = Connection::open(data_dir.join("stellaria.db"))?;
    conn.busy_timeout(std::time::Duration::from_secs(30))?;
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
    Ok(conn)
}

pub fn utc_now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

/// scrypt(password, salt=16 random bytes, n=16384, r=8, p=1, dklen=32) -> "hex(salt):hex(dk)"
pub fn hash_password(password: &str) -> Result<String, ApiError> {
    let salt_uuid = Uuid::new_v4();
    let salt = salt_uuid.as_bytes();
    let params = scrypt::Params::new(14, 8, 1, 32)
        .map_err(|_| ApiError::internal("Ошибка хеширования пароля"))?;
    let mut dk = [0u8; 32];
    scrypt::scrypt(password.as_bytes(), salt, &params, &mut dk)
        .map_err(|_| ApiError::internal("Ошибка хеширования пароля"))?;
    Ok(format!("{}:{}", hex::encode(salt), hex::encode(dk)))
}

pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    let Some((salt_hex, dk_hex)) = stored_hash.split_once(':') else {
        return false;
    };
    let Ok(salt) = hex::decode(salt_hex) else {
        return false;
    };
    let Ok(expected) = hex::decode(dk_hex) else {
        return false;
    };
    let Ok(params) = scrypt::Params::new(14, 8, 1, 32) else {
        return false;
    };
    let mut actual = vec![0u8; expected.len()];
    if scrypt::scrypt(password.as_bytes(), &salt, &params, &mut actual).is_err() {
        return false;
    }
    constant_time_eq(&actual, &expected)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut acc = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        acc |= x ^ y;
    }
    acc == 0
}

/// RSA-ключи для подписи профилей Yggdrasil (PKCS#8 PEM, 4096 бит).
pub struct RsaKeys {
    pub private: rsa::PrivateKey,
    pub public_pem: String,
}

pub fn load_or_create_rsa_keys(data_dir: &Path) -> anyhow::Result<RsaKeys> {
    use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey};

    std::fs::create_dir_all(data_dir)?;
    let priv_path = data_dir.join("yggdrasil_private.pem");
    let pub_path = data_dir.join("yggdrasil_public.pem");

    if priv_path.exists() && pub_path.exists() {
        let pem = std::fs::read_to_string(&priv_path)?;
        let private = rsa::PrivateKey::from_pkcs8_pem(&pem)?;
        let public_pem = std::fs::read_to_string(&pub_path)?;
        return Ok(RsaKeys { private, public_pem });
    }

    let bits: usize = std::env::var("STELLARIA_RSA_BITS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&b| b >= 2048)
        .unwrap_or(4096);
    let mut rng = rand::rngs::SysRng;
    let private = rsa::PrivateKey::new(&mut rng, bits)
        .map_err(|e| anyhow::anyhow!("RSA keygen failed: {e}"))?;
    let priv_doc = private
        .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
        .map_err(|e| anyhow::anyhow!("PKCS#8 encode failed: {e}"))?;
    let pub_doc = private
        .to_public_key()
        .to_public_key_pem(rsa::pkcs8::LineEnding::LF)
        .map_err(|e| anyhow::anyhow!("SPKI encode failed: {e}"))?;
    std::fs::write(&priv_path, priv_doc.as_bytes())?;
    std::fs::write(&pub_path, pub_doc.as_bytes())?;
    Ok(RsaKeys {
        private,
        public_pem: pub_doc,
    })
}
use rusqlite::{params, Row};

use crate::db::Db;

#[derive(Clone, Debug)]
pub struct UserRow {
    pub id: i64,
    pub uuid: String,
    pub username: String,
    pub password_hash: String,
    pub is_admin: bool,
    pub is_banned: bool,
    pub skin_hash: Option<String>,
    pub skin_model: String,
    pub cape_hash: Option<String>,
    pub provider: String,
    pub created_at: String,
}

impl UserRow {
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            uuid: row.get("uuid")?,
            username: row.get("username")?,
            password_hash: row.get("password_hash")?,
            is_admin: row.get::<_, i64>("is_admin")? != 0,
            is_banned: row.get::<_, i64>("is_banned")? != 0,
            skin_hash: row.get("skin_hash")?,
            skin_model: row.get("skin_model")?,
            cape_hash: row.get("cape_hash")?,
            provider: row
                .get::<_, Option<String>>("provider")
                .ok()
                .flatten()
                .unwrap_or_else(|| "stellaria".to_string()),
            created_at: row.get("created_at")?,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ModpackRow {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
    pub lan_mod: String,
    pub recommended_ram_mb: i64,
    pub revision: i64,
    pub is_published: bool,
    pub icon_filename: Option<String>,
    pub source_type: String,
    pub source_id: String,
    pub source_version_id: String,
    pub source_url: String,
    pub created_at: String,
    pub updated_at: String,
}

impl ModpackRow {
    pub fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            slug: row.get("slug")?,
            name: row.get("name")?,
            description: row.get("description")?,
            mc_version: row.get("mc_version")?,
            loader: row.get("loader")?,
            loader_version: row.get("loader_version")?,
            lan_mod: row.get("lan_mod")?,
            recommended_ram_mb: row.get("recommended_ram_mb")?,
            revision: row.get("revision")?,
            is_published: row.get::<_, i64>("is_published")? != 0,
            icon_filename: row.get("icon_filename")?,
            source_type: row.get("source_type").unwrap_or_else(|_| "custom".to_string()),
            source_id: row.get("source_id").unwrap_or_default(),
            source_version_id: row.get("source_version_id").unwrap_or_default(),
            source_url: row.get("source_url").unwrap_or_default(),
            created_at: row.get("created_at")?,
            updated_at: row.get("updated_at")?,
        })
    }
}

/// Аналог `dict(sqlite3.Row)` — все колонки строки в JSON.
pub fn row_to_json(row: &Row) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    let names = row.as_ref().column_names();
    for (idx, name) in names.into_iter().enumerate() {
        let value = match row.get::<_, rusqlite::types::Value>(idx) {
            Ok(rusqlite::types::Value::Null) => serde_json::Value::Null,
            Ok(rusqlite::types::Value::Integer(i)) => serde_json::json!(i),
            Ok(rusqlite::types::Value::Real(r)) => serde_json::json!(r),
            Ok(rusqlite::types::Value::Text(t)) => serde_json::json!(t),
            Ok(rusqlite::types::Value::Blob(b)) => serde_json::json!(String::from_utf8_lossy(&b)),
            Err(_) => serde_json::Value::Null,
        };
        map.insert(name.to_string(), value);
    }
    serde_json::Value::Object(map)
}

pub fn get_setting(db: &Db, key: &str, default: &str) -> String {
    db.with(|conn| {
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_else(|_| default.to_string())
    })
}

pub fn set_setting(db: &Db, key: &str, value: &str) -> Result<(), rusqlite::Error> {
    db.with(|conn| {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    })
}

pub fn get_curseforge_api_key(db: &Db) -> String {
    let from_env = std::env::var("STELLARIA_CURSEFORGE_API_KEY")
        .ok()
        .filter(|v| !v.is_empty());
    from_env
        .unwrap_or_else(|| get_setting(db, "curseforge_api_key", ""))
        .trim()
        .to_string()
}
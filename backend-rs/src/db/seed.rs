use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::config::ServerConfig;
use crate::db::{hash_password, utc_now_iso};

pub fn seed_news(conn: &Connection) -> anyhow::Result<()> {
    let has_news: bool = conn
        .prepare("SELECT id FROM news LIMIT 1")?
        .query_map([], |r| r.get::<_, i64>(0))?
        .next()
        .is_some();
    if !has_news {
        let now = utc_now_iso();
        conn.execute(
            "INSERT INTO news (tag, title, body, pinned, author, created_at) VALUES (?1, ?2, ?3, ?4, 'admin', ?5)",
            params!["ОБНОВЛЕНИЕ", "Stellaria Launcher 2.0",
                "Добавлены объёмные 3D-слои скинов, привязка сборок Modrinth и CurseForge, быстрая смена сборки в лобби и локальная игра с друзьями без VPN.",
                1i64, now],
        )?;
        conn.execute(
            "INSERT INTO news (tag, title, body, pinned, author, created_at) VALUES (?1, ?2, ?3, ?4, 'admin', ?5)",
            params!["ИНФО", "Как поставить свой скин и плащ",
                "Откройте раздел «Мой скин» слева: можно выбрать образ из каталога, найти скин по любому нику Mojang/Ely.by или перетащить свой PNG.",
                0i64, now],
        )?;
    }
    Ok(())
}

/// Safe idempotent migration for existing databases.
pub fn migrate_modpacks(conn: &Connection) -> anyhow::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(modpacks)")?;
    let existing_cols: std::collections::HashSet<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .filter_map(Result::ok)
        .collect();
    drop(stmt);
    for (col_name, col_def) in [
        ("source_type", "TEXT NOT NULL DEFAULT 'custom'"),
        ("source_id", "TEXT NOT NULL DEFAULT ''"),
        ("source_version_id", "TEXT NOT NULL DEFAULT ''"),
        ("source_url", "TEXT NOT NULL DEFAULT ''"),
    ] {
        if !existing_cols.contains(col_name) {
            conn.execute(&format!("ALTER TABLE modpacks ADD COLUMN {col_name} {col_def}"), [])?;
        }
    }
    Ok(())
}

pub fn seed_settings(conn: &Connection, cfg: &ServerConfig) -> anyhow::Result<()> {
    for (k, v) in [
        ("require_invite", if cfg.require_invite { "1" } else { "0" }),
        ("public_url", cfg.public_url.as_str()),
        ("server_name", cfg.server_name.as_str()),
        ("curseforge_api_key", ""),
    ] {
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![k, v],
        )?;
    }
    Ok(())
}

pub fn seed_admin(conn: &Connection, cfg: &ServerConfig) -> anyhow::Result<()> {
    let has_admin: bool = conn
        .prepare("SELECT id FROM users WHERE is_admin = 1 LIMIT 1")?
        .query_map([], |r| r.get::<_, i64>(0))?
        .next()
        .is_some();
    if !has_admin {
        let pwd_hash = hash_password(&cfg.admin_pass)
            .map_err(|e| anyhow::anyhow!("{}", e.detail))?;
        conn.execute(
            "INSERT INTO users (uuid, username, password_hash, is_admin, is_banned, skin_model, created_at) VALUES (?1, ?2, ?3, 1, 0, 'classic', ?4)",
            params![Uuid::new_v4().simple().to_string(), cfg.admin_user, pwd_hash, utc_now_iso()],
        )?;
    }
    Ok(())
}

pub fn seed_invites(conn: &Connection) -> anyhow::Result<()> {
    let has_invite: bool = conn
        .prepare("SELECT code FROM invites LIMIT 1")?
        .query_map([], |r| r.get::<_, String>(0))?
        .next()
        .is_some();
    if !has_invite {
        conn.execute(
            "INSERT INTO invites (code, max_uses, used_count, created_by, created_at, note) VALUES ('STELLARIA-START', 50, 0, 'system', ?1, 'Стартовый инвайт для друзей')",
            params![utc_now_iso()],
        )?;
    }
    Ok(())
}
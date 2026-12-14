use crate::config::ServerConfig;
use crate::db::{seed, Db};

const CREATE_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT UNIQUE NOT NULL,
    username TEXT UNIQUE COLLATE NOCASE NOT NULL,
    password_hash TEXT NOT NULL,
    is_admin INTEGER NOT NULL DEFAULT 0,
    is_banned INTEGER NOT NULL DEFAULT 0,
    skin_hash TEXT,
    skin_model TEXT NOT NULL DEFAULT 'classic',
    cape_hash TEXT,
    provider TEXT NOT NULL DEFAULT 'stellaria',
    created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS tokens (
    access_token TEXT PRIMARY KEY,
    client_token TEXT NOT NULL,
    user_id INTEGER NOT NULL,
    is_admin_session INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS invites (
    code TEXT PRIMARY KEY,
    max_uses INTEGER NOT NULL DEFAULT 1,
    used_count INTEGER NOT NULL DEFAULT 0,
    created_by TEXT,
    created_at TEXT NOT NULL,
    note TEXT DEFAULT ''
);
CREATE TABLE IF NOT EXISTS modpacks (
    id TEXT PRIMARY KEY,
    slug TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    mc_version TEXT NOT NULL,
    loader TEXT NOT NULL DEFAULT 'vanilla',
    loader_version TEXT NOT NULL DEFAULT '',
    lan_mod TEXT NOT NULL DEFAULT 'e4mc',
    recommended_ram_mb INTEGER NOT NULL DEFAULT 4096,
    revision INTEGER NOT NULL DEFAULT 1,
    is_published INTEGER NOT NULL DEFAULT 1,
    icon_filename TEXT,
    source_type TEXT NOT NULL DEFAULT 'custom',
    source_id TEXT NOT NULL DEFAULT '',
    source_version_id TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS news (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    tag TEXT NOT NULL DEFAULT 'ОБНОВЛЕНИЕ',
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    pinned INTEGER NOT NULL DEFAULT 0,
    author TEXT NOT NULL DEFAULT 'admin',
    created_at TEXT NOT NULL
);
"#;

pub fn init_db(db: &Db, cfg: &ServerConfig) -> anyhow::Result<()> {
    db.with(|conn| -> anyhow::Result<()> {
        conn.execute_batch(CREATE_SQL)?;
        // Миграция: колонка provider для аккаунтов, зарегистрированных через Ely.by.
        let has_provider: bool = conn
            .prepare("SELECT provider FROM users LIMIT 1")
            .is_ok();
        if !has_provider {
            conn.execute_batch("ALTER TABLE users ADD COLUMN provider TEXT NOT NULL DEFAULT 'stellaria'")?;
        }
        seed::seed_news(conn)?;
        seed::migrate_modpacks(conn)?;
        seed::seed_settings(conn, cfg)?;
        seed::seed_admin(conn, cfg)?;
        seed::seed_invites(conn)?;
        Ok(())
    })
}
from __future__ import annotations

import hashlib
import hmac
import os
import sqlite3
import threading
import uuid
from contextlib import contextmanager
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterator

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import rsa

from .config import ensure_dirs, get_data_dir, load_config

_DB_LOCK = threading.RLock()


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def get_db_path() -> Path:
    return get_data_dir() / "stellaria.db"


@contextmanager
def get_conn() -> Iterator[sqlite3.Connection]:
    with _DB_LOCK:
        conn = sqlite3.connect(str(get_db_path()), timeout=30.0, check_same_thread=False)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA journal_mode=WAL;")
        conn.execute("PRAGMA foreign_keys=ON;")
        try:
            yield conn
            conn.commit()
        except Exception:
            conn.rollback()
            raise
        finally:
            conn.close()


def hash_password(password: str) -> str:
    salt = os.urandom(16)
    dk = hashlib.scrypt(password.encode("utf-8"), salt=salt, n=16384, r=8, p=1, dklen=32)
    return f"{salt.hex()}:{dk.hex()}"


def verify_password(password: str, stored_hash: str) -> bool:
    try:
        salt_hex, dk_hex = stored_hash.split(":", 1)
        salt = bytes.fromhex(salt_hex)
        expected = bytes.fromhex(dk_hex)
        actual = hashlib.scrypt(password.encode("utf-8"), salt=salt, n=16384, r=8, p=1, dklen=32)
        return hmac.compare_digest(actual, expected)
    except Exception:
        return False


def load_or_create_rsa_keys() -> tuple[rsa.RSAPrivateKey, str]:
    ensure_dirs()
    data_dir = get_data_dir()
    priv_path = data_dir / "yggdrasil_private.pem"
    pub_path = data_dir / "yggdrasil_public.pem"

    if priv_path.exists() and pub_path.exists():
        private_key = serialization.load_pem_private_key(
            priv_path.read_bytes(),
            password=None,
        )
        public_pem = pub_path.read_text(encoding="utf-8")
        return private_key, public_pem

    private_key = rsa.generate_private_key(public_exponent=65537, key_size=4096)
    priv_pem = private_key.private_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PrivateFormat.PKCS8,
        encryption_algorithm=serialization.NoEncryption(),
    )
    pub_pem = private_key.public_key().public_bytes(
        encoding=serialization.Encoding.PEM,
        format=serialization.PublicFormat.SubjectPublicKeyInfo,
    )
    priv_path.write_bytes(priv_pem)
    pub_path.write_bytes(pub_pem)
    return private_key, pub_pem.decode("utf-8")


def init_db() -> None:
    ensure_dirs()
    cfg = load_config()
    with get_conn() as conn:
        conn.executescript(
            """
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
            """
        )

        # Seed starter news / changelog if empty
        news_row = conn.execute("SELECT id FROM news LIMIT 1").fetchone()
        if not news_row:
            now = utc_now_iso()
            conn.execute(
                """
                INSERT INTO news (tag, title, body, pinned, author, created_at)
                VALUES (?, ?, ?, ?, 'admin', ?)
                """,
                (
                    "ОБНОВЛЕНИЕ",
                    "Stellaria Launcher 2.0",
                    "Добавлены объёмные 3D-слои скинов, привязка сборок Modrinth и CurseForge, быстрая смена сборки в лобби и локальная игра с друзьями без VPN.",
                    1,
                    now,
                ),
            )
            conn.execute(
                """
                INSERT INTO news (tag, title, body, pinned, author, created_at)
                VALUES (?, ?, ?, ?, 'admin', ?)
                """,
                (
                    "ИНФО",
                    "Как поставить свой скин и плащ",
                    "Откройте раздел «Мой скин» слева: можно выбрать образ из каталога, найти скин по любому нику Mojang/Ely.by или перетащить свой PNG.",
                    0,
                    now,
                ),
            )

        # Safe idempotent migration for existing databases
        existing_cols = {
            row["name"] for row in conn.execute("PRAGMA table_info(modpacks)").fetchall()
        }
        migrations = {
            "source_type": "TEXT NOT NULL DEFAULT 'custom'",
            "source_id": "TEXT NOT NULL DEFAULT ''",
            "source_version_id": "TEXT NOT NULL DEFAULT ''",
            "source_url": "TEXT NOT NULL DEFAULT ''",
        }
        for col_name, col_def in migrations.items():
            if col_name not in existing_cols:
                conn.execute(f"ALTER TABLE modpacks ADD COLUMN {col_name} {col_def}")

        # Seed default settings if absent
        defaults = {
            "require_invite": "1" if cfg.require_invite else "0",
            "public_url": cfg.public_url,
            "server_name": cfg.server_name,
            "curseforge_api_key": "",
        }
        for k, v in defaults.items():
            conn.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?, ?)",
                (k, v),
            )

        # Seed admin user if no admin exists
        admin_row = conn.execute("SELECT id FROM users WHERE is_admin = 1 LIMIT 1").fetchone()
        if not admin_row:
            conn.execute(
                """
                INSERT INTO users (uuid, username, password_hash, is_admin, is_banned, skin_model, created_at)
                VALUES (?, ?, ?, 1, 0, 'classic', ?)
                """,
                (uuid.uuid4().hex, cfg.admin_user, hash_password(cfg.admin_pass), utc_now_iso()),
            )

        # Seed starter invite code if no invites exist
        inv_row = conn.execute("SELECT code FROM invites LIMIT 1").fetchone()
        if not inv_row:
            conn.execute(
                """
                INSERT INTO invites (code, max_uses, used_count, created_by, created_at, note)
                VALUES ('STELLARIA-START', 50, 0, 'system', ?, 'Стартовый инвайт для друзей')
                """,
                (utc_now_iso(),),
            )


def get_setting(key: str, default: str = "") -> str:
    with get_conn() as conn:
        row = conn.execute("SELECT value FROM settings WHERE key = ?", (key,)).fetchone()
        return row["value"] if row else default


def set_setting(key: str, value: str) -> None:
    with get_conn() as conn:
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )


def get_curseforge_api_key() -> str:
    return (os.environ.get("STELLARIA_CURSEFORGE_API_KEY") or get_setting("curseforge_api_key", "")).strip()

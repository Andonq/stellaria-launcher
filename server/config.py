from __future__ import annotations

import json
import os
from dataclasses import dataclass, asdict
from pathlib import Path

BASE_DIR = Path(__file__).resolve().parent


@dataclass
class ServerConfig:
    host: str = "0.0.0.0"
    port: int = 8765
    public_url: str = "http://127.0.0.1:8765"
    admin_user: str = "admin"
    admin_pass: str = "stellaria"
    require_invite: bool = True
    server_name: str = "Stellaria"


def get_data_dir() -> Path:
    env_dir = os.environ.get("STELLARIA_SERVER_DATA_DIR") or os.environ.get("STELLARIA_DATA_DIR")
    if env_dir:
        return Path(env_dir).resolve()
    return (BASE_DIR / "data").resolve()


def get_textures_dir() -> Path:
    return get_data_dir() / "textures"


def get_modpacks_dir() -> Path:
    return get_data_dir() / "modpacks"


def get_config_path() -> Path:
    return get_data_dir() / "config.json"


def ensure_dirs() -> None:
    get_data_dir().mkdir(parents=True, exist_ok=True)
    get_textures_dir().mkdir(parents=True, exist_ok=True)
    get_modpacks_dir().mkdir(parents=True, exist_ok=True)


def load_config() -> ServerConfig:
    ensure_dirs()
    cfg_path = get_config_path()
    data: dict = {}
    if cfg_path.exists():
        try:
            data = json.loads(cfg_path.read_text(encoding="utf-8"))
        except Exception:
            data = {}

    cfg = ServerConfig(
        host=os.environ.get("STELLARIA_HOST", data.get("host", "0.0.0.0")),
        port=int(os.environ.get("STELLARIA_PORT", data.get("port", 8765))),
        public_url=os.environ.get("STELLARIA_PUBLIC_URL", data.get("public_url", "http://127.0.0.1:8765")).rstrip("/"),
        admin_user=os.environ.get("STELLARIA_ADMIN_USER", data.get("admin_user", "admin")),
        admin_pass=os.environ.get("STELLARIA_ADMIN_PASS", data.get("admin_pass", "stellaria")),
        require_invite=bool(data.get("require_invite", True)),
        server_name=str(data.get("server_name", "Stellaria")),
    )
    if not cfg_path.exists():
        save_config(cfg)
    return cfg


def save_config(cfg: ServerConfig) -> None:
    ensure_dirs()
    get_config_path().write_text(
        json.dumps(asdict(cfg), indent=2, ensure_ascii=False),
        encoding="utf-8",
    )

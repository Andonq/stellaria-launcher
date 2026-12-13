from __future__ import annotations

import json
import os
from dataclasses import dataclass, field, asdict
from pathlib import Path
from typing import Any


def get_data_dir() -> Path:
    env_dir = os.environ.get("STELLARIA_LAUNCHER_DATA_DIR") or os.environ.get("STELLARIA_DATA_DIR")
    if env_dir:
        return Path(env_dir).resolve()
    appdata = os.environ.get("APPDATA")
    if appdata:
        return (Path(appdata) / "Stellaria").resolve()
    return (Path.home() / ".stellaria").resolve()


def get_instances_dir() -> Path:
    d = get_data_dir() / "instances"
    d.mkdir(parents=True, exist_ok=True)
    return d


def get_runtimes_dir() -> Path:
    d = get_data_dir() / "runtimes"
    d.mkdir(parents=True, exist_ok=True)
    return d


def get_tools_dir() -> Path:
    d = get_data_dir() / "tools"
    d.mkdir(parents=True, exist_ok=True)
    return d


def get_cache_dir() -> Path:
    d = get_data_dir() / "cache"
    d.mkdir(parents=True, exist_ok=True)
    return d


def get_config_path() -> Path:
    d = get_data_dir()
    d.mkdir(parents=True, exist_ok=True)
    return d / "config.json"


@dataclass
class LauncherConfig:
    server_url: str = "http://127.0.0.1:8765"
    ram_mb: int = 4096
    jvm_args: str = ""
    auto_lan_share: bool = False
    lan_broadcast: bool = True
    java_override: str = ""
    auth: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def load_config() -> LauncherConfig:
    path = get_config_path()
    data: dict[str, Any] = {}
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            data = {}
    cfg = LauncherConfig(
        server_url=str(data.get("server_url", "http://127.0.0.1:8765")).rstrip("/"),
        ram_mb=int(data.get("ram_mb", 4096)),
        jvm_args=str(data.get("jvm_args", "")),
        auto_lan_share=bool(data.get("auto_lan_share", False)),
        lan_broadcast=bool(data.get("lan_broadcast", True)),
        java_override=str(data.get("java_override", "")),
        auth=dict(data.get("auth") or {}),
    )
    if not path.exists():
        save_config(cfg)
    return cfg


def save_config(cfg: LauncherConfig) -> None:
    path = get_config_path()
    path.write_text(json.dumps(cfg.to_dict(), indent=2, ensure_ascii=False), encoding="utf-8")

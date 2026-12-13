from __future__ import annotations

import socket
import sys
import threading
import time
from pathlib import Path
from typing import Iterator

import pytest
import uvicorn

ROOT_DIR = Path(__file__).resolve().parent.parent
if str(ROOT_DIR) not in sys.path:
    sys.path.insert(0, str(ROOT_DIR))


def find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


@pytest.fixture()
def isolated_env(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    server_data = tmp_path / "server_data"
    launcher_data = tmp_path / "launcher_data"
    server_data.mkdir(parents=True, exist_ok=True)
    launcher_data.mkdir(parents=True, exist_ok=True)
    monkeypatch.setenv("STELLARIA_DATA_DIR", str(server_data))
    monkeypatch.setenv("STELLARIA_PUBLIC_URL", "http://127.0.0.1:8765")
    return tmp_path


@pytest.fixture()
def running_server(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Iterator[str]:
    server_data = tmp_path / "server_data"
    launcher_data = tmp_path / "launcher_data"
    server_data.mkdir(parents=True, exist_ok=True)
    launcher_data.mkdir(parents=True, exist_ok=True)

    port = find_free_port()
    base_url = f"http://127.0.0.1:{port}"
    monkeypatch.setenv("STELLARIA_SERVER_DATA_DIR", str(server_data))
    monkeypatch.setenv("STELLARIA_LAUNCHER_DATA_DIR", str(launcher_data))
    monkeypatch.setenv("STELLARIA_PUBLIC_URL", base_url)

    from server.config import ensure_dirs
    from server.database import init_db, load_or_create_rsa_keys
    from server.main import app
    from server.relay import _ROOMS

    _ROOMS.clear()
    ensure_dirs()
    init_db()
    load_or_create_rsa_keys()

    config = uvicorn.Config(app, host="127.0.0.1", port=port, log_level="error")
    srv = uvicorn.Server(config)
    t = threading.Thread(target=srv.run, daemon=True)
    t.start()

    for _ in range(50):
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                break
        except OSError:
            time.sleep(0.05)

    yield base_url

    srv.should_exit = True
    t.join(timeout=3)
    _ROOMS.clear()

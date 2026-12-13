from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import threading
import time
import urllib.request
import webbrowser
from pathlib import Path

import uvicorn

ROOT_DIR = Path(__file__).resolve().parent.parent
if str(ROOT_DIR) not in sys.path:
    sys.path.insert(0, str(ROOT_DIR))

from launcher.config import get_data_dir  # noqa: E402
from launcher.local_server import app, runtime  # noqa: E402

PREFERRED_PORT = 18765


def _find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def _is_stellaria_launcher_running(port: int) -> bool:
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/launcher-ping", timeout=0.6) as resp:
            if resp.status == 200:
                data = json.loads(resp.read().decode("utf-8"))
                return bool(data.get("stellaria_launcher"))
    except Exception:
        return False
    return False


def _choose_launcher_port() -> tuple[int, bool]:
    if _is_stellaria_launcher_running(PREFERRED_PORT):
        return PREFERRED_PORT, True
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            s.bind(("127.0.0.1", PREFERRED_PORT))
        return PREFERRED_PORT, False
    except OSError:
        return _find_free_port(), False


def _is_port_open(host: str, port: int) -> bool:
    try:
        with socket.create_connection((host, port), timeout=0.4):
            return True
    except OSError:
        return False


def _maybe_autostart_local_backend() -> uvicorn.Server | None:
    url = runtime.cfg.server_url.rstrip("/")
    if url not in ("http://127.0.0.1:8765", "http://localhost:8765"):
        return None
    if _is_port_open("127.0.0.1", 8765):
        return None
    if not (ROOT_DIR / "server" / "main.py").exists():
        return None

    try:
        from server.main import app as backend_app

        cfg = uvicorn.Config(backend_app, host="0.0.0.0", port=8765, log_level="warning")
        srv = uvicorn.Server(cfg)
        t = threading.Thread(target=srv.run, daemon=True)
        t.start()
        for _ in range(30):
            if _is_port_open("127.0.0.1", 8765):
                break
            time.sleep(0.1)
        return srv
    except Exception:
        return None


def _find_app_browser() -> str | None:
    candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ]
    for path in candidates:
        if os.path.exists(path):
            return path
    return None


def _launch_browser_window(url: str) -> subprocess.Popen[bytes] | None:
    browser_exe = _find_app_browser()
    if browser_exe:
        profile_dir = get_data_dir() / "browser_profile"
        profile_dir.mkdir(parents=True, exist_ok=True)
        return subprocess.Popen(
            [
                browser_exe,
                f"--app={url}",
                f"--user-data-dir={profile_dir}",
                "--window-size=1260,800",
                "--disable-features=Translate",
                "--disable-background-mode",
                "--no-first-run",
                "--no-default-browser-check",
            ]
        )
    webbrowser.open(url)
    return None


def main() -> None:
    port, already_running = _choose_launcher_port()
    url = f"http://127.0.0.1:{port}"

    if already_running:
        _launch_browser_window(url)
        return

    backend_srv = _maybe_autostart_local_backend()

    config = uvicorn.Config(app, host="127.0.0.1", port=port, log_level="warning")
    server = uvicorn.Server(config)

    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()

    for _ in range(50):
        if _is_port_open("127.0.0.1", port):
            break
        time.sleep(0.1)

    proc = _launch_browser_window(url)
    started_at = time.monotonic()
    runtime.touch_ui()

    try:
        while True:
            time.sleep(2.0)
            now = time.monotonic()
            in_grace = (now - started_at) < 25.0
            has_sse = len(runtime.subscribers) > 0
            recent_ping = (now - runtime.last_ui_seen) < 15.0
            game_alive = runtime.game_proc is not None and runtime.game_proc.poll() is None
            proc_alive = proc is not None and proc.poll() is None

            if not (in_grace or has_sse or recent_ping or game_alive or proc_alive):
                break
    except KeyboardInterrupt:
        pass
    finally:
        server.should_exit = True
        if backend_srv is not None:
            backend_srv.should_exit = True
        thread.join(timeout=3)


if __name__ == "__main__":
    main()

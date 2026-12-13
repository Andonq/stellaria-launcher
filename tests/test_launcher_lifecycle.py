from __future__ import annotations

import socket
import time

import pytest
from fastapi.testclient import TestClient


def _get_closed_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def test_launcher_ping_updates_last_ui_seen(tmp_path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("STELLARIA_LAUNCHER_DATA_DIR", str(tmp_path / "lnch"))
    from launcher.local_server import app, runtime

    runtime.last_ui_seen = time.monotonic() - 100.0
    before = runtime.last_ui_seen

    with TestClient(app) as client:
        r = client.get("/api/launcher-ping")
        assert r.status_code == 200
        assert r.json() == {"stellaria_launcher": True, "ok": True}
        assert runtime.last_ui_seen > before


@pytest.mark.asyncio
async def test_api_client_connect_error_returns_clean_502() -> None:
    from launcher.api_client import ApiError, StellariaApiClient

    closed_port = _get_closed_port()
    client = StellariaApiClient(f"http://127.0.0.1:{closed_port}")

    with pytest.raises(ApiError) as exc_info:
        await client.login("Andonq02", "password123")

    assert exc_info.value.status_code == 502
    assert "Не удалось подключиться к серверу Stellaria" in str(exc_info.value)


def test_skin_cape_catalog_and_system_info(tmp_path, monkeypatch: pytest.MonkeyPatch) -> None:
    import io
    from PIL import Image

    monkeypatch.setenv("STELLARIA_LAUNCHER_DATA_DIR", str(tmp_path / "lnch"))
    from launcher.local_server import app

    with TestClient(app) as client:
        r_skins = client.get("/api/catalog/skins")
        assert r_skins.status_code == 200
        skins = r_skins.json()["skins"]
        assert len(skins) == 16

        r_skin_png = client.get(skins[0]["preview_url"])
        assert r_skin_png.status_code == 200
        assert r_skin_png.headers["content-type"] == "image/png"
        im = Image.open(io.BytesIO(r_skin_png.content))
        assert im.size == (64, 64)

        r_capes = client.get("/api/catalog/capes")
        assert r_capes.status_code == 200
        capes = r_capes.json()["capes"]
        assert len(capes) == 10

        r_cape_png = client.get(capes[0]["preview_url"])
        assert r_cape_png.status_code == 200
        im_cape = Image.open(io.BytesIO(r_cape_png.content))
        assert im_cape.size == (64, 32)

        r_sys = client.get("/api/system-info")
        assert r_sys.status_code == 200
        assert r_sys.json()["total_ram_mb"] > 0

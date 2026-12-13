from __future__ import annotations

import io
import zipfile
from pathlib import Path

import httpx
import pytest


def _build_pack_zip() -> bytes:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as zf:
        # Wrapped in a single outer folder to verify smart prefix stripping
        zf.writestr("MyCoolPack/mods/a.jar", b"mod-a-v1")
        zf.writestr("MyCoolPack/config/test.cfg", b"difficulty=hard\n")
    return buf.getvalue()


@pytest.mark.asyncio
async def test_modpack_upload_and_incremental_sync(running_server: str) -> None:
    from launcher.api_client import StellariaApiClient
    from launcher.config import get_instances_dir
    from launcher.mc_engine import sync_modpack

    async with httpx.AsyncClient(base_url=running_server) as client:
        # Admin login
        r_adm = await client.post(
            "/api/admin/login",
            json={"username": "admin", "password": "stellaria"},
        )
        assert r_adm.status_code == 200
        adm_headers = {"Authorization": f"Bearer {r_adm.json()['access_token']}"}

        # Create modpack
        r_pack = await client.post(
            "/api/admin/modpacks",
            headers=adm_headers,
            json={
                "slug": "stellar-test",
                "name": "Stellar Test",
                "description": "Test pack",
                "mc_version": "1.20.1",
                "loader": "fabric",
                "lan_mod": "e4mc",
                "recommended_ram_mb": 4096,
                "is_published": True,
            },
        )
        assert r_pack.status_code == 200
        pack_id = r_pack.json()["modpack"]["id"]

        # Upload ZIP
        zip_bytes = _build_pack_zip()
        r_zip = await client.post(
            f"/api/admin/modpacks/{pack_id}/upload-zip",
            headers=adm_headers,
            data={"replace": "true"},
            files={"file": ("pack.zip", zip_bytes, "application/zip")},
        )
        assert r_zip.status_code == 200
        assert r_zip.json()["modpack"]["revision"] == 2
        paths = [f["path"] for f in r_zip.json()["files"]]
        assert paths == ["config/test.cfg", "mods/a.jar"]

        # Register player
        r_reg = await client.post(
            "/api/auth/register",
            json={"username": "PlayerSync", "password": "pw1234", "invite_code": "STELLARIA-START"},
        )
        assert r_reg.status_code == 200
        player_token = r_reg.json()["access_token"]

        # Initial sync via launcher mc_engine
        api = StellariaApiClient(running_server, token=player_token)
        res1 = await sync_modpack(api, pack_id)
        inst_dir: Path = res1["instance_dir"]
        assert inst_dir == get_instances_dir() / "stellar-test"
        assert (inst_dir / "mods" / "a.jar").read_bytes() == b"mod-a-v1"
        assert (inst_dir / "config" / "test.cfg").read_bytes() == b"difficulty=hard\n"

        # Simulate player's own save and options
        (inst_dir / "saves" / "my_world").mkdir(parents=True, exist_ok=True)
        (inst_dir / "saves" / "my_world" / "level.dat").write_bytes(b"PLAYER_WORLD_DATA")
        (inst_dir / "options.txt").write_text("fov:90\n", encoding="utf-8")

        # Admin adds mods/b.jar and deletes mods/a.jar
        r_add = await client.post(
            f"/api/admin/modpacks/{pack_id}/files",
            headers=adm_headers,
            data={"subdir": "mods"},
            files=[("files", ("b.jar", b"mod-b-v1", "application/java-archive"))],
        )
        assert r_add.status_code == 200
        assert r_add.json()["modpack"]["revision"] == 3

        r_del = await client.delete(
            f"/api/admin/modpacks/{pack_id}/files",
            headers=adm_headers,
            params={"path": "mods/a.jar"},
        )
        assert r_del.status_code == 200
        assert r_del.json()["modpack"]["revision"] == 4

        # Path traversal guard check
        r_trav = await client.delete(
            f"/api/admin/modpacks/{pack_id}/files",
            headers=adm_headers,
            params={"path": "../secret.txt"},
        )
        assert r_trav.status_code == 400

        # Incremental sync on launcher
        res2 = await sync_modpack(api, pack_id)
        assert res2["downloaded_count"] == 1
        assert not (inst_dir / "mods" / "a.jar").exists()
        assert (inst_dir / "mods" / "b.jar").read_bytes() == b"mod-b-v1"

        # Player saves and options MUST remain intact
        assert (inst_dir / "saves" / "my_world" / "level.dat").read_bytes() == b"PLAYER_WORLD_DATA"
        assert (inst_dir / "options.txt").read_text(encoding="utf-8") == "fov:90\n"

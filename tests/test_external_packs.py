from __future__ import annotations

import hashlib
import io
import json
import zipfile
from pathlib import Path

import httpx
import pytest
from PIL import Image


def _make_png(color: tuple[int, int, int, int] = (90, 120, 240, 255)) -> bytes:
    img = Image.new("RGBA", (64, 64), color)
    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()


def _make_mrpack(
    *,
    mc_version: str = "1.20.1",
    loader_key: str = "fabric-loader",
    loader_ver: str = "0.15.11",
    ext_files: list[dict] | None = None,
    overrides: dict[str, bytes] | None = None,
    client_overrides: dict[str, bytes] | None = None,
) -> bytes:
    index = {
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0.0",
        "name": "Fabulous Test",
        "dependencies": {
            "minecraft": mc_version,
            loader_key: loader_ver,
        },
        "files": ext_files or [],
    }
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("modrinth.index.json", json.dumps(index))
        for k, v in (overrides or {}).items():
            zf.writestr(f"overrides/{k}", v)
        for k, v in (client_overrides or {}).items():
            zf.writestr(f"client-overrides/{k}", v)
    return buf.getvalue()


def test_external_ref_parsers_and_archive_parsers() -> None:
    from server.external_packs import (
        parse_curseforge_ref,
        parse_modrinth_ref,
        parse_mrpack_bytes,
    )

    assert parse_modrinth_ref("https://modrinth.com/modpack/fabulously-optimized") == ("fabulously-optimized", None)
    assert parse_modrinth_ref("https://modrinth.com/modpack/fabulously-optimized/version/v5.1") == (
        "fabulously-optimized",
        "v5.1",
    )
    assert parse_modrinth_ref("sop-pack") == ("sop-pack", None)

    assert parse_curseforge_ref("https://www.curseforge.com/minecraft/modpacks/all-the-mods-9") == (
        None,
        "all-the-mods-9",
        None,
    )
    assert parse_curseforge_ref("https://www.curseforge.com/minecraft/modpacks/rlcraft/files/4612990") == (
        None,
        "rlcraft",
        4612990,
    )
    assert parse_curseforge_ref("420123") == (420123, None, None)

    raw_mrpack = _make_mrpack(
        loader_key="neoforge",
        loader_ver="21.1.10",
        mc_version="1.21.1",
        ext_files=[
            {
                "path": "mods/sodium.jar",
                "hashes": {"sha1": "abc", "sha512": "def"},
                "env": {"client": "required", "server": "unsupported"},
                "downloads": ["https://cdn.modrinth.com/data/x/sodium.jar"],
                "fileSize": 1234,
            },
            {
                "path": "mods/server-only.jar",
                "hashes": {"sha1": "111"},
                "env": {"client": "unsupported", "server": "required"},
                "downloads": ["https://cdn.modrinth.com/data/y/server-only.jar"],
                "fileSize": 999,
            },
        ],
        overrides={"config/common.toml": b"a=1\n"},
        client_overrides={"config/common.toml": b"a=2\n", "options.txt": b"lang:ru_ru\n"},
    )
    parsed = parse_mrpack_bytes(raw_mrpack)
    assert parsed["mc_version"] == "1.21.1"
    assert parsed["loader"] == "neoforge"
    assert parsed["loader_version"] == "21.1.10"
    assert len(parsed["external_files"]) == 1
    assert parsed["external_files"][0]["path"] == "mods/sodium.jar"
    assert parsed["overrides"]["config/common.toml"] == b"a=2\n"
    assert parsed["overrides"]["options.txt"] == b"lang:ru_ru\n"


@pytest.mark.asyncio
async def test_curseforge_zip_parser_with_mocked_api(monkeypatch: pytest.MonkeyPatch) -> None:
    from server import external_packs

    cf_manifest = {
        "minecraft": {
            "version": "1.20.1",
            "modLoaders": [{"id": "forge-47.2.0", "primary": True}],
        },
        "name": "CF Test",
        "overrides": "overrides",
        "files": [{"projectID": 100, "fileID": 555666}],
    }
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("manifest.json", json.dumps(cf_manifest))
        zf.writestr("overrides/config/cf.cfg", b"ok=true\n")

    async def _fake_resolve(manifest_dict, api_key):
        assert api_key == "test-cf-key"
        return [
            {
                "path": "mods/jei.jar",
                "url": "https://edge.forgecdn.net/files/555/666/jei.jar",
                "fallback_urls": [],
                "sha1": "deadbeef",
                "sha512": "",
                "size": 100,
            }
        ]

    monkeypatch.setattr(external_packs, "resolve_curseforge_manifest", _fake_resolve)
    parsed = await external_packs.parse_curseforge_zip_bytes(buf.getvalue(), "test-cf-key")
    assert parsed["mc_version"] == "1.20.1"
    assert parsed["loader"] == "forge"
    assert parsed["loader_version"] == "47.2.0"
    assert parsed["overrides"]["config/cf.cfg"] == b"ok=true\n"
    assert parsed["external_files"][0]["path"] == "mods/jei.jar"


@pytest.mark.asyncio
async def test_custom_pack_avatar_and_external_import_sync(
    running_server: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    from launcher.api_client import StellariaApiClient
    from launcher.mc_engine import sync_modpack
    from server import modpacks as server_modpacks

    async with httpx.AsyncClient(base_url=running_server) as client:
        r_adm = await client.post("/api/admin/login", json={"username": "admin", "password": "stellaria"})
        assert r_adm.status_code == 200
        adm_headers = {"Authorization": f"Bearer {r_adm.json()['access_token']}"}

        # 1. Custom pack + avatar upload/fetch/delete
        r_custom = await client.post(
            "/api/admin/modpacks",
            headers=adm_headers,
            json={
                "slug": "my-avatar-pack",
                "name": "My Avatar Pack",
                "mc_version": "1.20.1",
                "loader": "fabric",
            },
        )
        assert r_custom.status_code == 200
        custom_id = r_custom.json()["modpack"]["id"]

        png_bytes = _make_png((255, 100, 120, 255))
        r_icon = await client.post(
            f"/api/admin/modpacks/{custom_id}/icon",
            headers=adm_headers,
            files={"file": ("avatar.png", png_bytes, "image/png")},
        )
        assert r_icon.status_code == 200
        assert r_icon.json()["modpack"]["icon_url"] == f"/api/modpacks/{custom_id}/icon"

        r_get_icon = await client.get(f"/api/modpacks/{custom_id}/icon")
        assert r_get_icon.status_code == 200
        assert r_get_icon.content == png_bytes

        r_del_icon = await client.delete(f"/api/admin/modpacks/{custom_id}/icon", headers=adm_headers)
        assert r_del_icon.status_code == 200
        assert r_del_icon.json()["modpack"]["icon_url"] is None

        # 2. Mock Modrinth import + real launcher sync of external_files + overrides
        ext_mod_v1 = b"external-mod-jar-v1"
        ext_mod_v1_sha1 = hashlib.sha1(ext_mod_v1).hexdigest()
        ext_mod_v2 = b"external-mod-jar-v2"
        ext_mod_v2_sha1 = hashlib.sha1(ext_mod_v2).hexdigest()

        # Serve mocked CDN jar files via textures or an auxiliary pack file URL on running_server
        # Using a local tiny HTTP server via FastAPI app route or separate route on running_server:
        # Let's reuse custom pack's uploaded file URLs on running_server? Those require auth, while external CDN is public.
        # Better: spin up a tiny asyncio HTTP server serving the mock CDN bytes!
        import asyncio

        cdn_files = {
            "/cdn/mod1.jar": ext_mod_v1,
            "/cdn/mod2.jar": ext_mod_v2,
            "/cdn/icon.png": _make_png((50, 220, 180, 255)),
        }

        async def _cdn_handler(reader: asyncio.StreamReader, writer: asyncio.StreamWriter):
            req = await reader.read(4096)
            first_line = req.decode("utf-8", errors="replace").splitlines()[0]
            path = first_line.split(" ")[1] if len(first_line.split(" ")) > 1 else "/"
            body = cdn_files.get(path)
            if body is None:
                writer.write(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
            else:
                hdr = f"HTTP/1.1 200 OK\r\nContent-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode("ascii")
                writer.write(hdr + body)
            await writer.drain()
            writer.close()

        cdn_srv = await asyncio.start_server(_cdn_handler, "127.0.0.1", 0)
        cdn_port = int(cdn_srv.sockets[0].getsockname()[1])
        cdn_base = f"http://127.0.0.1:{cdn_port}"

        mrpack_v1 = _make_mrpack(
            mc_version="1.20.1",
            loader_key="fabric-loader",
            loader_ver="0.15.11",
            ext_files=[
                {
                    "path": "mods/mod1.jar",
                    "hashes": {"sha1": ext_mod_v1_sha1},
                    "env": {"client": "required"},
                    "downloads": [f"{cdn_base}/cdn/mod1.jar"],
                    "fileSize": len(ext_mod_v1),
                }
            ],
            overrides={"config/mr.cfg": b"v=1\n"},
        )
        mrpack_v2 = _make_mrpack(
            mc_version="1.20.1",
            loader_key="fabric-loader",
            loader_ver="0.15.11",
            ext_files=[
                {
                    "path": "mods/mod2.jar",
                    "hashes": {"sha1": ext_mod_v2_sha1},
                    "env": {"client": "required"},
                    "downloads": [f"{cdn_base}/cdn/mod2.jar"],
                    "fileSize": len(ext_mod_v2),
                }
            ],
            overrides={"config/mr.cfg": b"v=2\n"},
        )

        try:
            async def _fake_lookup(query: str):
                return {
                    "provider": "modrinth",
                    "project_id": "MR123456",
                    "slug": "fabulous-mr",
                    "name": "Fabulous MR",
                    "description": "Linked from Modrinth",
                    "icon_url": f"{cdn_base}/cdn/icon.png",
                    "source_url": "https://modrinth.com/modpack/fabulous-mr",
                    "preferred_version_id": "ver2",
                    "versions": [
                        {
                            "id": "ver1",
                            "name": "v1.0",
                            "version_number": "1.0",
                            "game_versions": ["1.20.1"],
                            "loaders": ["fabric"],
                            "download_url": "https://mock.local/v1.mrpack",
                        },
                        {
                            "id": "ver2",
                            "name": "v2.0",
                            "version_number": "2.0",
                            "game_versions": ["1.20.1"],
                            "loaders": ["fabric"],
                            "download_url": "https://mock.local/v2.mrpack",
                        },
                    ],
                }

            async def _fake_download_bytes(url: str, headers=None, timeout=120.0):
                if url.endswith("v1.mrpack"):
                    return mrpack_v1
                if url.endswith("v2.mrpack"):
                    return mrpack_v2
                raise AssertionError(f"Unexpected archive url: {url}")

            monkeypatch.setattr(server_modpacks, "lookup_modrinth_pack", _fake_lookup)
            monkeypatch.setattr(server_modpacks, "download_bytes", _fake_download_bytes)

            # Import v1
            r_imp1 = await client.post(
                "/api/admin/modpacks/external/import",
                headers=adm_headers,
                json={
                    "provider": "modrinth",
                    "project_id": "MR123456",
                    "version_id": "ver1",
                    "lan_mod": "e4mc",
                },
            )
            assert r_imp1.status_code == 200
            imp1 = r_imp1.json()
            pack_id = imp1["modpack"]["id"]
            assert imp1["modpack"]["source_type"] == "modrinth"
            assert imp1["modpack"]["icon_url"] == f"/api/modpacks/{pack_id}/icon"
            assert len(imp1["external_files"]) == 1

            # Register player & sync v1
            r_reg = await client.post(
                "/api/auth/register",
                json={"username": "ModrinthPlayer", "password": "pw1234", "invite_code": "STELLARIA-START"},
            )
            assert r_reg.status_code == 200
            api = StellariaApiClient(running_server, token=r_reg.json()["access_token"])

            sync1 = await sync_modpack(api, pack_id)
            inst_dir: Path = sync1["instance_dir"]
            assert (inst_dir / "mods" / "mod1.jar").read_bytes() == ext_mod_v1
            assert (inst_dir / "config" / "mr.cfg").read_bytes() == b"v=1\n"

            # Add player's save to verify preservation
            (inst_dir / "saves" / "world").mkdir(parents=True, exist_ok=True)
            (inst_dir / "saves" / "world" / "level.dat").write_bytes(b"KEEP_ME")

            # Second sync with no changes -> 0 downloads
            sync1_repeat = await sync_modpack(api, pack_id)
            assert sync1_repeat["downloaded_count"] == 0

            # Update linked modpack to v2
            r_imp2 = await client.post(
                "/api/admin/modpacks/external/import",
                headers=adm_headers,
                json={
                    "provider": "modrinth",
                    "project_id": "MR123456",
                    "version_id": "ver2",
                    "pack_id": pack_id,
                    "lan_mod": "e4mc",
                },
            )
            assert r_imp2.status_code == 200
            assert r_imp2.json()["modpack"]["revision"] == 2

            sync2 = await sync_modpack(api, pack_id)
            assert not (inst_dir / "mods" / "mod1.jar").exists()
            assert (inst_dir / "mods" / "mod2.jar").read_bytes() == ext_mod_v2
            assert (inst_dir / "config" / "mr.cfg").read_bytes() == b"v=2\n"
            assert (inst_dir / "saves" / "world" / "level.dat").read_bytes() == b"KEEP_ME"
        finally:
            cdn_srv.close()
            await cdn_srv.wait_closed()

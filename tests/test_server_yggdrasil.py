from __future__ import annotations

import base64
import io
import json

import httpx
import pytest
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding
from fastapi.testclient import TestClient
from PIL import Image


def _make_png(width: int, height: int, color: tuple[int, int, int, int] = (120, 80, 220, 255)) -> bytes:
    img = Image.new("RGBA", (width, height), color)
    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()


def test_register_skins_and_yggdrasil_signature(isolated_env) -> None:
    from server.main import app

    with TestClient(app) as client:
        # Health check
        r = client.get("/api/health")
        assert r.status_code == 200
        assert r.json()["status"] == "ok"

        # Invite-gated registration rejects invalid/missing invite
        r_bad = client.post(
            "/api/auth/register",
            json={"username": "FriendOne", "password": "secret123", "invite_code": "WRONG"},
        )
        assert r_bad.status_code == 400

        # Valid registration with starter invite
        r_reg = client.post(
            "/api/auth/register",
            json={"username": "FriendOne", "password": "secret123", "invite_code": "STELLARIA-START"},
        )
        assert r_reg.status_code == 200
        reg_data = r_reg.json()
        token = reg_data["access_token"]
        user = reg_data["user"]
        assert user["username"] == "FriendOne"
        assert len(user["uuid"]) == 32

        headers = {"Authorization": f"Bearer {token}"}

        # Reject invalid skin dimensions
        bad_skin = _make_png(50, 50)
        r_bad_skin = client.post(
            "/api/skins/upload",
            headers=headers,
            data={"model": "classic"},
            files={"file": ("bad.png", bad_skin, "image/png")},
        )
        assert r_bad_skin.status_code == 400

        # Upload valid Slim 64x64 skin and 64x32 cape
        skin_bytes = _make_png(64, 64, (200, 100, 50, 255))
        r_skin = client.post(
            "/api/skins/upload",
            headers=headers,
            data={"model": "slim"},
            files={"file": ("skin.png", skin_bytes, "image/png")},
        )
        assert r_skin.status_code == 200
        assert r_skin.json()["user"]["skin_model"] == "slim"
        skin_url = r_skin.json()["user"]["skin_url"]
        assert skin_url.startswith("/textures/")

        cape_bytes = _make_png(64, 32, (40, 200, 180, 255))
        r_cape = client.post(
            "/api/capes/upload",
            headers=headers,
            files={"file": ("cape.png", cape_bytes, "image/png")},
        )
        assert r_cape.status_code == 200
        assert r_cape.json()["user"]["cape_url"].startswith("/textures/")

        # Fetch texture directly
        r_tex = client.get(skin_url)
        assert r_tex.status_code == 200
        assert r_tex.headers["content-type"] == "image/png"

        # Yggdrasil metadata & RSA public key
        r_ygg = client.get("/api/yggdrasil")
        assert r_ygg.status_code == 200
        ygg_meta = r_ygg.json()
        assert ygg_meta["meta"]["implementationName"] == "stellaria"
        pub_key = serialization.load_pem_public_key(ygg_meta["signaturePublickey"].encode("utf-8"))

        # Yggdrasil authenticate
        r_auth = client.post(
            "/api/yggdrasil/authserver/authenticate",
            json={"username": "FriendOne", "password": "secret123", "requestUser": True},
        )
        assert r_auth.status_code == 200
        auth_data = r_auth.json()
        ygg_token = auth_data["accessToken"]
        profile_id = auth_data["selectedProfile"]["id"]
        assert len(profile_id) == 32

        # Join & hasJoined
        server_id = "testserver123456"
        r_join = client.post(
            "/api/yggdrasil/sessionserver/session/minecraft/join",
            json={"accessToken": ygg_token, "selectedProfile": profile_id, "serverId": server_id},
        )
        assert r_join.status_code == 204

        r_has = client.get(
            "/api/yggdrasil/sessionserver/session/minecraft/hasJoined",
            params={"username": "FriendOne", "serverId": server_id},
        )
        assert r_has.status_code == 200
        prof = r_has.json()
        assert prof["id"] == profile_id
        assert prof["name"] == "FriendOne"

        # Signed profile endpoint
        r_prof = client.get(
            f"/api/yggdrasil/sessionserver/session/minecraft/profile/{profile_id}",
            params={"unsigned": "false"},
        )
        assert r_prof.status_code == 200
        signed_prof = r_prof.json()
        tex_prop = signed_prof["properties"][0]
        assert tex_prop["name"] == "textures"
        value_b64 = tex_prop["value"]
        sig_bytes = base64.b64decode(tex_prop["signature"])

        # Cryptographically verify RSA PKCS1v15 + SHA1 signature
        pub_key.verify(
            sig_bytes,
            value_b64.encode("utf-8"),
            padding.PKCS1v15(),
            hashes.SHA1(),
        )

        decoded_textures = json.loads(base64.b64decode(value_b64).decode("utf-8"))
        assert decoded_textures["profileName"] == "FriendOne"
        assert decoded_textures["textures"]["SKIN"]["metadata"]["model"] == "slim"
        assert "CAPE" in decoded_textures["textures"]

from __future__ import annotations

import base64
import json
import threading
import time
import uuid
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric import padding
from fastapi import APIRouter, HTTPException, Request, Response
from fastapi.responses import FileResponse, JSONResponse
from pydantic import BaseModel

from .config import get_textures_dir
from .database import (
    get_conn,
    get_setting,
    load_or_create_rsa_keys,
    utc_now_iso,
    verify_password,
)

router = APIRouter()

_SESSIONS_LOCK = threading.RLock()
_JOIN_SESSIONS: dict[str, dict[str, Any]] = {}
_SESSION_TTL_SECONDS = 60.0


def _ygg_error(status: int, error: str, message: str, cause: str | None = None) -> JSONResponse:
    payload: dict[str, Any] = {"error": error, "errorMessage": message}
    if cause:
        payload["cause"] = cause
    return JSONResponse(status_code=status, content=payload)


def _resolve_base_url(request: Request) -> str:
    configured = get_setting("public_url", "").strip().rstrip("/")
    if configured:
        return configured
    return str(request.base_url).rstrip("/")


def _skin_domains(request: Request) -> list[str]:
    domains = {"127.0.0.1", "localhost"}
    pub = get_setting("public_url", "").strip()
    if pub:
        host = urlparse(pub).hostname
        if host:
            domains.add(host)
    if request.url.hostname:
        domains.add(request.url.hostname)
    return sorted(domains)


def build_signed_profile(user_row: Any, base_url: str, signed: bool = True) -> dict[str, Any]:
    uid = user_row["uuid"].replace("-", "").lower()
    username = user_row["username"]

    textures_map: dict[str, Any] = {}
    if user_row["skin_hash"]:
        skin_entry: dict[str, Any] = {
            "url": f"{base_url}/textures/{user_row['skin_hash']}.png"
        }
        if user_row["skin_model"] == "slim":
            skin_entry["metadata"] = {"model": "slim"}
        textures_map["SKIN"] = skin_entry

    if user_row["cape_hash"]:
        textures_map["CAPE"] = {
            "url": f"{base_url}/textures/{user_row['cape_hash']}.png"
        }

    textures_payload = {
        "timestamp": int(time.time() * 1000),
        "profileId": uid,
        "profileName": username,
        "textures": textures_map,
    }
    value_b64 = base64.b64encode(
        json.dumps(textures_payload, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    ).decode("ascii")

    prop: dict[str, str] = {"name": "textures", "value": value_b64}
    if signed:
        private_key, _ = load_or_create_rsa_keys()
        sig_bytes = private_key.sign(
            value_b64.encode("utf-8"),
            padding.PKCS1v15(),
            hashes.SHA1(),
        )
        prop["signature"] = base64.b64encode(sig_bytes).decode("ascii")

    return {
        "id": uid,
        "name": username,
        "properties": [prop],
    }


def _profile_summary(user_row: Any) -> dict[str, str]:
    return {
        "id": user_row["uuid"].replace("-", "").lower(),
        "name": user_row["username"],
    }


@router.get("/api/yggdrasil")
@router.get("/api/yggdrasil/")
async def yggdrasil_root(request: Request) -> dict[str, Any]:
    _, public_pem = load_or_create_rsa_keys()
    server_name = get_setting("server_name", "Stellaria")
    return {
        "meta": {
            "serverName": server_name,
            "implementationName": "stellaria",
            "implementationVersion": "1.0.0",
            "feature.non_email_login": True,
        },
        "skinDomains": _skin_domains(request),
        "signaturePublickey": public_pem,
    }


class AuthRequest(BaseModel):
    username: str
    password: str
    clientToken: str | None = None
    requestUser: bool = False


@router.post("/api/yggdrasil/authserver/authenticate")
async def ygg_authenticate(body: AuthRequest) -> Response:
    with get_conn() as conn:
        user = conn.execute(
            "SELECT * FROM users WHERE username = ?",
            (body.username.strip(),),
        ).fetchone()
        if not user or not verify_password(body.password, user["password_hash"]):
            return _ygg_error(
                403,
                "ForbiddenOperationException",
                "Invalid credentials. Invalid username or password.",
            )
        if user["is_banned"]:
            return _ygg_error(403, "ForbiddenOperationException", "User account is banned.")

        client_token = body.clientToken or uuid.uuid4().hex
        access_token = uuid.uuid4().hex + uuid.uuid4().hex
        conn.execute(
            """
            INSERT INTO tokens (access_token, client_token, user_id, is_admin_session, created_at)
            VALUES (?, ?, ?, 0, ?)
            """,
            (access_token, client_token, user["id"], utc_now_iso()),
        )

    prof = _profile_summary(user)
    resp: dict[str, Any] = {
        "accessToken": access_token,
        "clientToken": client_token,
        "availableProfiles": [prof],
        "selectedProfile": prof,
    }
    if body.requestUser:
        resp["user"] = {"id": prof["id"], "properties": []}
    return JSONResponse(status_code=200, content=resp)


class TokenPairRequest(BaseModel):
    accessToken: str
    clientToken: str | None = None
    requestUser: bool = False


@router.post("/api/yggdrasil/authserver/refresh")
async def ygg_refresh(body: TokenPairRequest) -> Response:
    with get_conn() as conn:
        row = conn.execute(
            """
            SELECT t.access_token, t.client_token, u.*
            FROM tokens t
            JOIN users u ON u.id = t.user_id
            WHERE t.access_token = ?
            """,
            (body.accessToken,),
        ).fetchone()
        if not row or (body.clientToken and row["client_token"] != body.clientToken):
            return _ygg_error(403, "ForbiddenOperationException", "Invalid token.")
        if row["is_banned"]:
            return _ygg_error(403, "ForbiddenOperationException", "User account is banned.")

        new_access = uuid.uuid4().hex + uuid.uuid4().hex
        client_token = body.clientToken or row["client_token"]
        conn.execute("DELETE FROM tokens WHERE access_token = ?", (body.accessToken,))
        conn.execute(
            """
            INSERT INTO tokens (access_token, client_token, user_id, is_admin_session, created_at)
            VALUES (?, ?, ?, 0, ?)
            """,
            (new_access, client_token, row["id"], utc_now_iso()),
        )

    prof = _profile_summary(row)
    resp: dict[str, Any] = {
        "accessToken": new_access,
        "clientToken": client_token,
        "selectedProfile": prof,
    }
    if body.requestUser:
        resp["user"] = {"id": prof["id"], "properties": []}
    return JSONResponse(status_code=200, content=resp)


@router.post("/api/yggdrasil/authserver/validate")
async def ygg_validate(body: TokenPairRequest) -> Response:
    with get_conn() as conn:
        row = conn.execute(
            """
            SELECT t.client_token, u.is_banned
            FROM tokens t
            JOIN users u ON u.id = t.user_id
            WHERE t.access_token = ?
            """,
            (body.accessToken,),
        ).fetchone()
    if not row or row["is_banned"] or (body.clientToken and row["client_token"] != body.clientToken):
        return _ygg_error(403, "ForbiddenOperationException", "Invalid token.")
    return Response(status_code=204)


@router.post("/api/yggdrasil/authserver/invalidate")
async def ygg_invalidate(body: TokenPairRequest) -> Response:
    with get_conn() as conn:
        conn.execute("DELETE FROM tokens WHERE access_token = ?", (body.accessToken,))
    return Response(status_code=204)


class SignoutRequest(BaseModel):
    username: str
    password: str


@router.post("/api/yggdrasil/authserver/signout")
async def ygg_signout(body: SignoutRequest) -> Response:
    with get_conn() as conn:
        user = conn.execute(
            "SELECT id, password_hash FROM users WHERE username = ?",
            (body.username.strip(),),
        ).fetchone()
        if not user or not verify_password(body.password, user["password_hash"]):
            return _ygg_error(403, "ForbiddenOperationException", "Invalid credentials.")
        conn.execute("DELETE FROM tokens WHERE user_id = ?", (user["id"],))
    return Response(status_code=204)


class JoinRequest(BaseModel):
    accessToken: str
    selectedProfile: str
    serverId: str


@router.post("/api/yggdrasil/sessionserver/session/minecraft/join")
async def ygg_join(body: JoinRequest) -> Response:
    req_uuid = body.selectedProfile.replace("-", "").lower()
    with get_conn() as conn:
        row = conn.execute(
            """
            SELECT u.uuid, u.username, u.is_banned
            FROM tokens t
            JOIN users u ON u.id = t.user_id
            WHERE t.access_token = ?
            """,
            (body.accessToken,),
        ).fetchone()
    if not row or row["is_banned"] or row["uuid"].replace("-", "").lower() != req_uuid:
        return _ygg_error(403, "ForbiddenOperationException", "Invalid token or profile.")

    now = time.time()
    with _SESSIONS_LOCK:
        expired = [sid for sid, item in _JOIN_SESSIONS.items() if now - item["ts"] > _SESSION_TTL_SECONDS]
        for sid in expired:
            _JOIN_SESSIONS.pop(sid, None)
        _JOIN_SESSIONS[body.serverId] = {
            "uuid": row["uuid"].replace("-", "").lower(),
            "username": row["username"],
            "ts": now,
        }
    return Response(status_code=204)


@router.get("/api/yggdrasil/sessionserver/session/minecraft/hasJoined")
async def ygg_has_joined(request: Request, username: str, serverId: str) -> Response:
    now = time.time()
    with _SESSIONS_LOCK:
        entry = _JOIN_SESSIONS.pop(serverId, None)
    if not entry or (now - entry["ts"] > _SESSION_TTL_SECONDS):
        return Response(status_code=204)
    if entry["username"].lower() != username.strip().lower():
        return Response(status_code=204)

    with get_conn() as conn:
        user = conn.execute(
            "SELECT * FROM users WHERE uuid = ? AND is_banned = 0",
            (entry["uuid"],),
        ).fetchone()
    if not user:
        return Response(status_code=204)

    base_url = _resolve_base_url(request)
    return JSONResponse(status_code=200, content=build_signed_profile(user, base_url, signed=True))


@router.get("/api/yggdrasil/sessionserver/session/minecraft/profile/{profile_uuid}")
async def ygg_profile(request: Request, profile_uuid: str, unsigned: bool = True) -> Response:
    clean_uuid = profile_uuid.replace("-", "").lower()
    with get_conn() as conn:
        user = conn.execute("SELECT * FROM users WHERE uuid = ?", (clean_uuid,)).fetchone()
    if not user:
        return Response(status_code=204)
    base_url = _resolve_base_url(request)
    return JSONResponse(
        status_code=200,
        content=build_signed_profile(user, base_url, signed=not unsigned),
    )


@router.post("/api/yggdrasil/api/profiles/minecraft")
async def ygg_batch_profiles(usernames: list[str]) -> list[dict[str, str]]:
    clean_names = [u.strip() for u in usernames[:10] if isinstance(u, str) and u.strip()]
    if not clean_names:
        return []
    placeholders = ",".join("?" for _ in clean_names)
    with get_conn() as conn:
        rows = conn.execute(
            f"SELECT uuid, username FROM users WHERE username IN ({placeholders}) AND is_banned = 0",
            clean_names,
        ).fetchall()
    return [_profile_summary(r) for r in rows]


@router.get("/textures/{texture_hash}.png")
async def get_texture(texture_hash: str) -> FileResponse:
    if not all(c in "0123456789abcdef" for c in texture_hash.lower()) or len(texture_hash) != 64:
        raise HTTPException(status_code=404, detail="Texture not found")
    path = (get_textures_dir() / f"{texture_hash.lower()}.png").resolve()
    if not path.exists() or path.parent != get_textures_dir().resolve():
        raise HTTPException(status_code=404, detail="Texture not found")
    return FileResponse(path, media_type="image/png")

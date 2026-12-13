from __future__ import annotations

import hashlib
import io
import re
import secrets
import uuid
from typing import Any

from fastapi import APIRouter, Depends, File, Form, Header, HTTPException, UploadFile
from PIL import Image
from pydantic import BaseModel

from .config import get_textures_dir
from .database import (
    get_conn,
    get_curseforge_api_key,
    get_setting,
    hash_password,
    set_setting,
    utc_now_iso,
    verify_password,
)

router = APIRouter()

USERNAME_RE = re.compile(r"^[A-Za-z0-9_]{3,16}$")


def _extract_bearer(authorization: str | None) -> str:
    if not authorization:
        raise HTTPException(status_code=401, detail="Требуется авторизация")
    parts = authorization.split(" ", 1)
    if len(parts) == 2 and parts[0].lower() == "bearer":
        return parts[1].strip()
    return authorization.strip()


def get_current_user(authorization: str | None = Header(default=None)) -> dict[str, Any]:
    token = _extract_bearer(authorization)
    with get_conn() as conn:
        row = conn.execute(
            """
            SELECT u.*, t.access_token, t.client_token, t.is_admin_session
            FROM tokens t
            JOIN users u ON u.id = t.user_id
            WHERE t.access_token = ?
            """,
            (token,),
        ).fetchone()
    if not row:
        raise HTTPException(status_code=401, detail="Недействительный токен")
    if row["is_banned"]:
        raise HTTPException(status_code=403, detail="Аккаунт заблокирован")
    return dict(row)


def get_current_admin(user: dict[str, Any] = Depends(get_current_user)) -> dict[str, Any]:
    if not user.get("is_admin"):
        raise HTTPException(status_code=403, detail="Требуются права администратора")
    return user


def serialize_user(user: dict[str, Any] | Any) -> dict[str, Any]:
    skin_hash = user["skin_hash"]
    cape_hash = user["cape_hash"]
    return {
        "id": user["id"],
        "uuid": user["uuid"],
        "username": user["username"],
        "is_admin": bool(user["is_admin"]),
        "is_banned": bool(user["is_banned"]),
        "skin_hash": skin_hash,
        "skin_model": user["skin_model"] or "classic",
        "skin_url": f"/textures/{skin_hash}.png" if skin_hash else None,
        "cape_hash": cape_hash,
        "cape_url": f"/textures/{cape_hash}.png" if cape_hash else None,
        "created_at": user["created_at"],
    }


def _issue_session(conn, user_id: int, is_admin_session: bool = False) -> tuple[str, str]:
    access_token = uuid.uuid4().hex + uuid.uuid4().hex
    client_token = uuid.uuid4().hex
    conn.execute(
        """
        INSERT INTO tokens (access_token, client_token, user_id, is_admin_session, created_at)
        VALUES (?, ?, ?, ?, ?)
        """,
        (access_token, client_token, user_id, 1 if is_admin_session else 0, utc_now_iso()),
    )
    return access_token, client_token


class RegisterBody(BaseModel):
    username: str
    password: str
    invite_code: str = ""


class LoginBody(BaseModel):
    username: str
    password: str


@router.post("/api/auth/register")
async def register(body: RegisterBody) -> dict[str, Any]:
    username = body.username.strip()
    if not USERNAME_RE.match(username):
        raise HTTPException(
            status_code=400,
            detail="Ник должен содержать 3–16 символов (латиница, цифры, _)",
        )
    if len(body.password) < 4:
        raise HTTPException(status_code=400, detail="Пароль должен быть не короче 4 символов")

    require_invite = get_setting("require_invite", "1") == "1"
    invite_code = body.invite_code.strip()

    with get_conn() as conn:
        existing = conn.execute("SELECT id FROM users WHERE username = ?", (username,)).fetchone()
        if existing:
            raise HTTPException(status_code=409, detail="Этот ник уже занят")

        if require_invite:
            if not invite_code:
                raise HTTPException(status_code=400, detail="Требуется инвайт-код")
            inv = conn.execute("SELECT * FROM invites WHERE code = ?", (invite_code,)).fetchone()
            if not inv:
                raise HTTPException(status_code=400, detail="Неверный инвайт-код")
            if inv["used_count"] >= inv["max_uses"]:
                raise HTTPException(status_code=400, detail="Лимит использований инвайт-кода исчерпан")
            conn.execute(
                "UPDATE invites SET used_count = used_count + 1 WHERE code = ?",
                (invite_code,),
            )

        uid = uuid.uuid4().hex
        cur = conn.execute(
            """
            INSERT INTO users (uuid, username, password_hash, is_admin, is_banned, skin_model, created_at)
            VALUES (?, ?, ?, 0, 0, 'classic', ?)
            """,
            (uid, username, hash_password(body.password), utc_now_iso()),
        )
        user_id = cur.lastrowid
        access_token, client_token = _issue_session(conn, user_id)
        user_row = conn.execute("SELECT * FROM users WHERE id = ?", (user_id,)).fetchone()

    return {
        "access_token": access_token,
        "client_token": client_token,
        "user": serialize_user(user_row),
    }


@router.post("/api/auth/login")
async def login(body: LoginBody) -> dict[str, Any]:
    username = body.username.strip()
    with get_conn() as conn:
        user = conn.execute("SELECT * FROM users WHERE username = ?", (username,)).fetchone()
        if not user or not verify_password(body.password, user["password_hash"]):
            raise HTTPException(status_code=401, detail="Неверный ник или пароль")
        if user["is_banned"]:
            raise HTTPException(status_code=403, detail="Аккаунт заблокирован")
        access_token, client_token = _issue_session(conn, user["id"])
    return {
        "access_token": access_token,
        "client_token": client_token,
        "user": serialize_user(user),
    }


@router.get("/api/auth/me")
async def auth_me(user: dict[str, Any] = Depends(get_current_user)) -> dict[str, Any]:
    return {"user": serialize_user(user)}


def _validate_and_save_texture(raw_bytes: bytes, kind: str) -> str:
    if len(raw_bytes) > 4 * 1024 * 1024:
        raise HTTPException(status_code=400, detail="Файл слишком большой (максимум 4 МБ)")
    try:
        img = Image.open(io.BytesIO(raw_bytes))
        img.verify()
        img = Image.open(io.BytesIO(raw_bytes))
    except Exception:
        raise HTTPException(status_code=400, detail="Некорректный PNG-файл")

    if img.format != "PNG":
        raise HTTPException(status_code=400, detail="Текстура должна быть в формате PNG")

    w, h = img.size
    if kind == "skin":
        valid = (
            w in (64, 128, 256, 512, 1024)
            and (h == w or h * 2 == w)
        )
        if not valid:
            raise HTTPException(
                status_code=400,
                detail=f"Неверный размер скина ({w}x{h}). Ожидается 64x64, 64x32 или HD 1:1 / 2:1",
            )
    else:
        valid = (
            w in (64, 128, 256, 512, 1024)
            and (h * 2 == w or h == w)
        )
        if not valid:
            raise HTTPException(
                status_code=400,
                detail=f"Неверный размер плаща ({w}x{h}). Ожидается 64x32 или пропорциональный HD",
            )

    buf = io.BytesIO()
    img.convert("RGBA").save(buf, format="PNG")
    normalized = buf.getvalue()
    tex_hash = hashlib.sha256(normalized).hexdigest()
    tex_path = get_textures_dir() / f"{tex_hash}.png"
    tex_path.parent.mkdir(parents=True, exist_ok=True)
    if not tex_path.exists():
        tex_path.write_bytes(normalized)
    return tex_hash


@router.post("/api/skins/upload")
async def upload_skin(
    file: UploadFile = File(...),
    model: str = Form("classic"),
    user: dict[str, Any] = Depends(get_current_user),
) -> dict[str, Any]:
    skin_model = "slim" if model.strip().lower() == "slim" else "classic"
    raw = await file.read()
    tex_hash = _validate_and_save_texture(raw, kind="skin")

    with get_conn() as conn:
        conn.execute(
            "UPDATE users SET skin_hash = ?, skin_model = ? WHERE id = ?",
            (tex_hash, skin_model, user["id"]),
        )
        updated = conn.execute("SELECT * FROM users WHERE id = ?", (user["id"],)).fetchone()
    return {"user": serialize_user(updated)}


@router.delete("/api/skins")
async def delete_skin(user: dict[str, Any] = Depends(get_current_user)) -> dict[str, Any]:
    with get_conn() as conn:
        conn.execute("UPDATE users SET skin_hash = NULL, skin_model = 'classic' WHERE id = ?", (user["id"],))
        updated = conn.execute("SELECT * FROM users WHERE id = ?", (user["id"],)).fetchone()
    return {"user": serialize_user(updated)}


@router.post("/api/capes/upload")
async def upload_cape(
    file: UploadFile = File(...),
    user: dict[str, Any] = Depends(get_current_user),
) -> dict[str, Any]:
    raw = await file.read()
    tex_hash = _validate_and_save_texture(raw, kind="cape")

    with get_conn() as conn:
        conn.execute("UPDATE users SET cape_hash = ? WHERE id = ?", (tex_hash, user["id"]))
        updated = conn.execute("SELECT * FROM users WHERE id = ?", (user["id"],)).fetchone()
    return {"user": serialize_user(updated)}


@router.delete("/api/capes")
async def delete_cape(user: dict[str, Any] = Depends(get_current_user)) -> dict[str, Any]:
    with get_conn() as conn:
        conn.execute("UPDATE users SET cape_hash = NULL WHERE id = ?", (user["id"],))
        updated = conn.execute("SELECT * FROM users WHERE id = ?", (user["id"],)).fetchone()
    return {"user": serialize_user(updated)}


# ---------------- Admin Auth & Management ----------------

@router.post("/api/admin/login")
async def admin_login(body: LoginBody) -> dict[str, Any]:
    with get_conn() as conn:
        user = conn.execute(
            "SELECT * FROM users WHERE username = ?",
            (body.username.strip(),),
        ).fetchone()
        if not user or not verify_password(body.password, user["password_hash"]):
            raise HTTPException(status_code=401, detail="Неверный логин или пароль")
        if not user["is_admin"]:
            raise HTTPException(status_code=403, detail="У этого аккаунта нет прав администратора")
        if user["is_banned"]:
            raise HTTPException(status_code=403, detail="Аккаунт заблокирован")
        access_token, client_token = _issue_session(conn, user["id"], is_admin_session=True)
    return {
        "access_token": access_token,
        "client_token": client_token,
        "user": serialize_user(user),
    }


@router.get("/api/admin/users")
async def admin_list_users(_: dict[str, Any] = Depends(get_current_admin)) -> dict[str, Any]:
    with get_conn() as conn:
        rows = conn.execute("SELECT * FROM users ORDER BY is_admin DESC, id ASC").fetchall()
    return {"users": [serialize_user(r) for r in rows]}


class BanBody(BaseModel):
    banned: bool


@router.post("/api/admin/users/{user_id}/ban")
async def admin_ban_user(
    user_id: int,
    body: BanBody,
    admin: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    if user_id == admin["id"]:
        raise HTTPException(status_code=400, detail="Нельзя заблокировать самого себя")
    with get_conn() as conn:
        row = conn.execute("SELECT * FROM users WHERE id = ?", (user_id,)).fetchone()
        if not row:
            raise HTTPException(status_code=404, detail="Пользователь не найден")
        conn.execute("UPDATE users SET is_banned = ? WHERE id = ?", (1 if body.banned else 0, user_id))
        if body.banned:
            conn.execute("DELETE FROM tokens WHERE user_id = ?", (user_id,))
        updated = conn.execute("SELECT * FROM users WHERE id = ?", (user_id,)).fetchone()
    return {"user": serialize_user(updated)}


class ResetPasswordBody(BaseModel):
    new_password: str


@router.post("/api/admin/users/{user_id}/reset-password")
async def admin_reset_password(
    user_id: int,
    body: ResetPasswordBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    if len(body.new_password) < 4:
        raise HTTPException(status_code=400, detail="Пароль должен быть не короче 4 символов")
    with get_conn() as conn:
        row = conn.execute("SELECT id FROM users WHERE id = ?", (user_id,)).fetchone()
        if not row:
            raise HTTPException(status_code=404, detail="Пользователь не найден")
        conn.execute(
            "UPDATE users SET password_hash = ? WHERE id = ?",
            (hash_password(body.new_password), user_id),
        )
        conn.execute("DELETE FROM tokens WHERE user_id = ?", (user_id,))
    return {"ok": True}


@router.delete("/api/admin/users/{user_id}")
async def admin_delete_user(
    user_id: int,
    admin: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    if user_id == admin["id"]:
        raise HTTPException(status_code=400, detail="Нельзя удалить самого себя")
    with get_conn() as conn:
        cur = conn.execute("DELETE FROM users WHERE id = ?", (user_id,))
        if cur.rowcount == 0:
            raise HTTPException(status_code=404, detail="Пользователь не найден")
    return {"ok": True}


@router.get("/api/admin/invites")
async def admin_list_invites(_: dict[str, Any] = Depends(get_current_admin)) -> dict[str, Any]:
    with get_conn() as conn:
        rows = conn.execute("SELECT * FROM invites ORDER BY created_at DESC").fetchall()
    return {"invites": [dict(r) for r in rows]}


class InviteCreateBody(BaseModel):
    code: str | None = None
    max_uses: int = 10
    note: str = ""


@router.post("/api/admin/invites")
async def admin_create_invite(
    body: InviteCreateBody,
    admin: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    code = (body.code or "").strip()
    if not code:
        code = "STL-" + secrets.token_hex(4).upper()
    if body.max_uses < 1:
        raise HTTPException(status_code=400, detail="max_uses должен быть >= 1")
    with get_conn() as conn:
        existing = conn.execute("SELECT code FROM invites WHERE code = ?", (code,)).fetchone()
        if existing:
            raise HTTPException(status_code=409, detail="Такой инвайт-код уже существует")
        conn.execute(
            """
            INSERT INTO invites (code, max_uses, used_count, created_by, created_at, note)
            VALUES (?, ?, 0, ?, ?, ?)
            """,
            (code, body.max_uses, admin["username"], utc_now_iso(), body.note.strip()),
        )
        row = conn.execute("SELECT * FROM invites WHERE code = ?", (code,)).fetchone()
    return {"invite": dict(row)}


@router.delete("/api/admin/invites/{code}")
async def admin_delete_invite(
    code: str,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    with get_conn() as conn:
        cur = conn.execute("DELETE FROM invites WHERE code = ?", (code,))
        if cur.rowcount == 0:
            raise HTTPException(status_code=404, detail="Инвайт-код не найден")
    return {"ok": True}


@router.get("/api/admin/settings")
async def admin_get_settings(_: dict[str, Any] = Depends(get_current_admin)) -> dict[str, Any]:
    return {
        "require_invite": get_setting("require_invite", "1") == "1",
        "public_url": get_setting("public_url", "http://127.0.0.1:8765"),
        "server_name": get_setting("server_name", "Stellaria"),
        "curseforge_api_key": get_curseforge_api_key(),
    }


class SettingsUpdateBody(BaseModel):
    require_invite: bool | None = None
    public_url: str | None = None
    server_name: str | None = None
    curseforge_api_key: str | None = None


@router.put("/api/admin/settings")
async def admin_update_settings(
    body: SettingsUpdateBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    if body.require_invite is not None:
        set_setting("require_invite", "1" if body.require_invite else "0")
    if body.public_url is not None:
        set_setting("public_url", body.public_url.strip().rstrip("/"))
    if body.server_name is not None and body.server_name.strip():
        set_setting("server_name", body.server_name.strip())
    if body.curseforge_api_key is not None:
        set_setting("curseforge_api_key", body.curseforge_api_key.strip())
    return await admin_get_settings(_)


# ---------------- News & Launcher Changelog ----------------


def _ensure_news_table(conn: Any) -> None:
    conn.execute(
        """
        CREATE TABLE IF NOT EXISTS news (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            tag TEXT NOT NULL DEFAULT 'ОБНОВЛЕНИЕ',
            title TEXT NOT NULL,
            body TEXT NOT NULL DEFAULT '',
            pinned INTEGER NOT NULL DEFAULT 0,
            author TEXT NOT NULL DEFAULT 'admin',
            created_at TEXT NOT NULL
        )
        """
    )


class NewsWriteBody(BaseModel):
    tag: str = "ОБНОВЛЕНИЕ"
    title: str
    body: str = ""
    pinned: bool = False


@router.get("/api/news")
async def list_news() -> dict[str, Any]:
    with get_conn() as conn:
        _ensure_news_table(conn)
        rows = conn.execute(
            "SELECT * FROM news ORDER BY pinned DESC, id DESC LIMIT 30"
        ).fetchall()
    return {"news": [dict(r) for r in rows]}


@router.post("/api/admin/news")
async def admin_create_news(
    payload: NewsWriteBody,
    admin: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    title = payload.title.strip()
    if not title:
        raise HTTPException(status_code=400, detail="Введите заголовок новости")
    tag = (payload.tag or "ОБНОВЛЕНИЕ").strip()[:24].upper()
    with get_conn() as conn:
        _ensure_news_table(conn)
        cur = conn.execute(
            """
            INSERT INTO news (tag, title, body, pinned, author, created_at)
            VALUES (?, ?, ?, ?, ?, ?)
            """,
            (tag, title, payload.body.strip(), 1 if payload.pinned else 0, admin["username"], utc_now_iso()),
        )
        row = conn.execute("SELECT * FROM news WHERE id = ?", (cur.lastrowid,)).fetchone()
    return {"item": dict(row)}


@router.put("/api/admin/news/{news_id}")
async def admin_update_news(
    news_id: int,
    payload: NewsWriteBody,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    title = payload.title.strip()
    if not title:
        raise HTTPException(status_code=400, detail="Введите заголовок новости")
    tag = (payload.tag or "ОБНОВЛЕНИЕ").strip()[:24].upper()
    with get_conn() as conn:
        _ensure_news_table(conn)
        cur = conn.execute(
            """
            UPDATE news
            SET tag = ?, title = ?, body = ?, pinned = ?
            WHERE id = ?
            """,
            (tag, title, payload.body.strip(), 1 if payload.pinned else 0, news_id),
        )
        if cur.rowcount == 0:
            raise HTTPException(status_code=404, detail="Новость не найдена")
        row = conn.execute("SELECT * FROM news WHERE id = ?", (news_id,)).fetchone()
    return {"item": dict(row)}


@router.delete("/api/admin/news/{news_id}")
async def admin_delete_news(
    news_id: int,
    _: dict[str, Any] = Depends(get_current_admin),
) -> dict[str, Any]:
    with get_conn() as conn:
        _ensure_news_table(conn)
        cur = conn.execute("DELETE FROM news WHERE id = ?", (news_id,))
        if cur.rowcount == 0:
            raise HTTPException(status_code=404, detail="Новость не найдена")
    return {"ok": True}


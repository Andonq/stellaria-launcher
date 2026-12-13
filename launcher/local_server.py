from __future__ import annotations

import asyncio
import base64
import ctypes
import json
import os
import subprocess
import sys
import time
from collections import deque
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Any

from fastapi import FastAPI, File, Form, HTTPException, Request, Response, UploadFile
from fastapi.responses import FileResponse, StreamingResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel

from .api_client import ApiError, StellariaApiClient
from .config import get_data_dir, get_instances_dir, load_config, save_config
from .lan_tunnel import LanGuestTunnel, LanHostTunnel
from .mc_engine import launch_modpack, sync_modpack
from .skin_catalog import (
    CATALOG_CAPES,
    CATALOG_SKINS,
    get_preset_cape_png,
    get_preset_skin_png,
    lookup_skin_by_nickname,
)


def _resolve_ui_dir() -> Path:
    meipass = getattr(sys, "_MEIPASS", None)
    if meipass:
        bundled = Path(meipass) / "launcher" / "ui"
        if bundled.exists():
            return bundled
    return Path(__file__).resolve().parent / "ui"


UI_DIR = _resolve_ui_dir()


class LauncherRuntime:
    def __init__(self) -> None:
        self.cfg = load_config()
        self.subscribers: list[asyncio.Queue[dict[str, Any]]] = []
        self.logs: deque[str] = deque(maxlen=300)
        self.game_proc: subprocess.Popen[str] | None = None
        self.running_pack: dict[str, Any] | None = None
        self.detected_lan_port: int | None = None
        self.host_tunnel: LanHostTunnel | None = None
        self.host_room: dict[str, Any] | None = None
        self.guest_tunnel: LanGuestTunnel | None = None
        self.guest_room: dict[str, Any] | None = None
        self.busy: bool = False
        self.progress_message: str = ""
        self.progress_pct: int = 0
        self.last_ui_seen: float = time.monotonic()

    def touch_ui(self) -> None:
        self.last_ui_seen = time.monotonic()

    def api(self) -> StellariaApiClient:
        token = str(self.cfg.auth.get("access_token") or "")
        return StellariaApiClient(self.cfg.server_url, token=token)

    def emit(self, event_type: str, data: dict[str, Any]) -> None:
        payload = {"type": event_type, "data": data}
        dead: list[asyncio.Queue[dict[str, Any]]] = []
        for q in self.subscribers:
            try:
                q.put_nowait(payload)
            except Exception:
                dead.append(q)
        for q in dead:
            if q in self.subscribers:
                self.subscribers.remove(q)

    def push_progress(self, msg: str, pct: int) -> None:
        self.progress_message = msg
        self.progress_pct = pct
        self.emit("progress", {"message": msg, "percent": pct})

    def push_log(self, line: str) -> None:
        self.logs.append(line)
        self.emit("log", {"line": line})

    def state_snapshot(self) -> dict[str, Any]:
        return {
            "server_url": self.cfg.server_url,
            "ram_mb": self.cfg.ram_mb,
            "jvm_args": self.cfg.jvm_args,
            "auto_lan_share": self.cfg.auto_lan_share,
            "lan_broadcast": self.cfg.lan_broadcast,
            "java_override": self.cfg.java_override,
            "data_dir": str(get_data_dir()),
            "auth": self.cfg.auth,
            "busy": self.busy,
            "progress": {"message": self.progress_message, "percent": self.progress_pct},
            "game_running": self.game_proc is not None and self.game_proc.poll() is None,
            "running_pack": self.running_pack,
            "detected_lan_port": self.detected_lan_port,
            "host_room": self.host_room,
            "guest_room": self.guest_room,
            "guest_local_port": self.guest_tunnel.local_port if self.guest_tunnel else None,
            "logs": list(self.logs),
        }

    async def shutdown_tunnels(self) -> None:
        if self.host_tunnel:
            await self.host_tunnel.stop()
            self.host_tunnel = None
            self.host_room = None
        if self.guest_tunnel:
            await self.guest_tunnel.stop()
            self.guest_tunnel = None
            self.guest_room = None


runtime = LauncherRuntime()


@asynccontextmanager
async def lifespan(_: FastAPI):
    yield
    await runtime.shutdown_tunnels()


app = FastAPI(title="Stellaria Launcher Core", lifespan=lifespan)


@app.middleware("http")
async def _ui_activity_middleware(request: Request, call_next):
    runtime.touch_ui()
    return await call_next(request)


def _handle_api_err(exc: ApiError) -> HTTPException:
    return HTTPException(status_code=exc.status_code, detail=str(exc))


@app.get("/api/launcher-ping")
async def launcher_ping() -> dict[str, Any]:
    runtime.touch_ui()
    return {"stellaria_launcher": True, "ok": True}


@app.get("/")
async def index() -> FileResponse:
    return FileResponse(UI_DIR / "index.html")


if UI_DIR.exists():
    app.mount("/static", StaticFiles(directory=str(UI_DIR)), name="launcher_static")


@app.get("/api/state")
async def get_state() -> dict[str, Any]:
    return runtime.state_snapshot()


@app.get("/api/events")
async def sse_events() -> StreamingResponse:
    q: asyncio.Queue[dict[str, Any]] = asyncio.Queue(maxsize=200)
    runtime.subscribers.append(q)
    runtime.touch_ui()

    async def event_stream():
        try:
            yield f"data: {json.dumps({'type': 'snapshot', 'data': runtime.state_snapshot()}, ensure_ascii=False)}\n\n"
            while True:
                try:
                    msg = await asyncio.wait_for(q.get(), timeout=15.0)
                    runtime.touch_ui()
                    yield f"data: {json.dumps(msg, ensure_ascii=False)}\n\n"
                except asyncio.TimeoutError:
                    runtime.touch_ui()
                    yield ": keepalive\n\n"
        finally:
            if q in runtime.subscribers:
                runtime.subscribers.remove(q)

    return StreamingResponse(event_stream(), media_type="text/event-stream")


# ---------------- Auth & Skins ----------------

class LoginBody(BaseModel):
    username: str
    password: str
    server_url: str | None = None


class RegisterBody(BaseModel):
    username: str
    password: str
    invite_code: str = ""
    server_url: str | None = None


@app.post("/api/auth/login")
async def auth_login(body: LoginBody) -> dict[str, Any]:
    if body.server_url and body.server_url.strip():
        runtime.cfg.server_url = body.server_url.strip().rstrip("/")
        save_config(runtime.cfg)
    try:
        res = await runtime.api().login(body.username, body.password)
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth = {
        "access_token": res["access_token"],
        "client_token": res["client_token"],
        "user": res["user"],
    }
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.post("/api/auth/register")
async def auth_register(body: RegisterBody) -> dict[str, Any]:
    if body.server_url and body.server_url.strip():
        runtime.cfg.server_url = body.server_url.strip().rstrip("/")
        save_config(runtime.cfg)
    try:
        res = await runtime.api().register(body.username, body.password, body.invite_code)
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth = {
        "access_token": res["access_token"],
        "client_token": res["client_token"],
        "user": res["user"],
    }
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.post("/api/auth/logout")
async def auth_logout() -> dict[str, Any]:
    await runtime.shutdown_tunnels()
    runtime.cfg.auth = {}
    save_config(runtime.cfg)
    runtime.emit("auth", {})
    return {"ok": True}


@app.get("/api/auth/me")
async def auth_me() -> dict[str, Any]:
    if not runtime.cfg.auth.get("access_token"):
        raise HTTPException(status_code=401, detail="Не авторизован")
    try:
        res = await runtime.api().get_me()
    except ApiError as exc:
        if exc.status_code == 401:
            runtime.cfg.auth = {}
            save_config(runtime.cfg)
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    return res


@app.post("/api/skins/upload")
async def upload_skin(
    file: UploadFile = File(...),
    model: str = Form("classic"),
) -> dict[str, Any]:
    raw = await file.read()
    try:
        res = await runtime.api().upload_skin(raw, file.filename or "skin.png", model=model)
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.delete("/api/skins")
async def delete_skin() -> dict[str, Any]:
    try:
        res = await runtime.api().delete_skin()
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.post("/api/capes/upload")
async def upload_cape(file: UploadFile = File(...)) -> dict[str, Any]:
    raw = await file.read()
    try:
        res = await runtime.api().upload_cape(raw, file.filename or "cape.png")
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.delete("/api/capes")
async def delete_cape() -> dict[str, Any]:
    try:
        res = await runtime.api().delete_cape()
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


# ---------------- Skin & Cape Catalog + Nickname Lookup ----------------

@app.get("/api/catalog/skins")
async def list_catalog_skins() -> dict[str, Any]:
    return {
        "skins": [
            {
                "id": s["id"],
                "name": s["name"],
                "category": s["category"],
                "model": s["model"],
                "preview_url": f"/api/catalog/skins/{s['id']}.png",
            }
            for s in CATALOG_SKINS
        ]
    }


@app.get("/api/catalog/skins/{preset_id}.png")
async def get_catalog_skin_png(preset_id: str) -> Response:
    try:
        png_bytes, _ = get_preset_skin_png(preset_id)
    except KeyError:
        raise HTTPException(status_code=404, detail="Скин в каталоге не найден")
    return Response(content=png_bytes, media_type="image/png")


class ApplyPresetSkinBody(BaseModel):
    preset_id: str
    model: str | None = None


@app.post("/api/skins/apply-preset")
async def apply_preset_skin(body: ApplyPresetSkinBody) -> dict[str, Any]:
    try:
        png_bytes, default_model = get_preset_skin_png(body.preset_id)
    except KeyError:
        raise HTTPException(status_code=404, detail="Скин в каталоге не найден")
    model = (body.model or default_model).strip().lower()
    try:
        res = await runtime.api().upload_skin(png_bytes, f"{body.preset_id}.png", model=model)
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.get("/api/catalog/capes")
async def list_catalog_capes() -> dict[str, Any]:
    return {
        "capes": [
            {
                "id": c["id"],
                "name": c["name"],
                "preview_url": f"/api/catalog/capes/{c['id']}.png",
            }
            for c in CATALOG_CAPES
        ]
    }


@app.get("/api/catalog/capes/{cape_id}.png")
async def get_catalog_cape_png(cape_id: str) -> Response:
    try:
        png_bytes = get_preset_cape_png(cape_id)
    except KeyError:
        raise HTTPException(status_code=404, detail="Плащ в каталоге не найден")
    return Response(content=png_bytes, media_type="image/png")


class ApplyPresetCapeBody(BaseModel):
    cape_id: str


@app.post("/api/capes/apply-preset")
async def apply_preset_cape(body: ApplyPresetCapeBody) -> dict[str, Any]:
    try:
        png_bytes = get_preset_cape_png(body.cape_id)
    except KeyError:
        raise HTTPException(status_code=404, detail="Плащ в каталоге не найден")
    try:
        res = await runtime.api().upload_cape(png_bytes, f"{body.cape_id}.png")
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


@app.get("/api/skins/lookup/{nickname}")
async def lookup_nickname_skin(nickname: str) -> dict[str, Any]:
    try:
        return await lookup_skin_by_nickname(nickname)
    except ValueError as exc:
        raise HTTPException(status_code=404, detail=str(exc))


class ApplyBase64SkinBody(BaseModel):
    skin_b64: str
    model: str = "classic"
    cape_b64: str = ""


@app.post("/api/skins/apply-base64")
async def apply_base64_skin(body: ApplyBase64SkinBody) -> dict[str, Any]:
    try:
        skin_bytes = base64.b64decode(body.skin_b64)
    except Exception:
        raise HTTPException(status_code=400, detail="Некорректные данные скина")
    try:
        res = await runtime.api().upload_skin(skin_bytes, "nickname_skin.png", model=body.model)
        if body.cape_b64:
            cape_bytes = base64.b64decode(body.cape_b64)
            res = await runtime.api().upload_cape(cape_bytes, "nickname_cape.png")
    except ApiError as exc:
        raise _handle_api_err(exc)
    runtime.cfg.auth["user"] = res["user"]
    save_config(runtime.cfg)
    runtime.emit("auth", runtime.cfg.auth)
    return res


# ---------------- Modpacks & Game Launch ----------------

@app.get("/api/modpacks")
async def list_modpacks() -> dict[str, Any]:
    try:
        packs = await runtime.api().list_modpacks()
    except ApiError as exc:
        raise _handle_api_err(exc)
    instances_root = get_instances_dir()
    for p in packs:
        inst = instances_root / p["slug"]
        marker = inst / ".stellaria_managed.json"
        p["installed"] = marker.exists()
        local_rev = None
        if marker.exists():
            try:
                local_rev = json.loads(marker.read_text(encoding="utf-8")).get("revision")
            except Exception:
                local_rev = None
        p["local_revision"] = local_rev
        p["needs_update"] = bool(p["installed"] and local_rev is not None and local_rev != p.get("revision"))
    return {"modpacks": packs}


@app.get("/api/modpacks/{pack_id}/details")
async def get_modpack_details(pack_id: str) -> dict[str, Any]:
    try:
        manifest = await runtime.api().get_manifest(pack_id)
    except ApiError as exc:
        raise _handle_api_err(exc)

    pack = manifest["modpack"]
    inst = get_instances_dir() / pack["slug"]
    saves_dir = inst / "saves"
    worlds = sorted([d.name for d in saves_dir.iterdir() if d.is_dir()]) if saves_dir.exists() else []
    shots_dir = inst / "screenshots"
    screenshots_count = len(list(shots_dir.glob("*.png"))) if shots_dir.exists() else 0

    merged_files: list[dict[str, Any]] = []
    seen: set[str] = set()
    for entry in manifest.get("files", []):
        seen.add(entry["path"])
        merged_files.append({"path": entry["path"], "size": int(entry.get("size") or 0), "source": "server"})
    for entry in manifest.get("external_files", []):
        if entry["path"] not in seen:
            merged_files.append({"path": entry["path"], "size": int(entry.get("size") or 0), "source": "cdn"})
    merged_files.sort(key=lambda x: x["path"])

    mods = [
        {
            "name": Path(f["path"]).name,
            "path": f["path"],
            "size": f["size"],
            "source": f["source"],
        }
        for f in merged_files
        if f["path"].startswith("mods/") and f["path"].lower().endswith(".jar")
    ]

    return {
        "modpack": pack,
        "mods": mods,
        "files": merged_files,
        "worlds": worlds,
        "screenshots_count": screenshots_count,
    }


class PlayBody(BaseModel):
    quick_join_address: str = ""


@app.post("/api/modpacks/{pack_id}/play")
async def play_modpack(pack_id: str, body: PlayBody | None = None) -> dict[str, Any]:
    if runtime.busy:
        raise HTTPException(status_code=409, detail="Лаунчер уже готовит запуск")
    if runtime.game_proc and runtime.game_proc.poll() is None:
        raise HTTPException(status_code=409, detail="Игра уже запущена")
    user = runtime.cfg.auth.get("user")
    token = runtime.cfg.auth.get("access_token")
    if not user or not token:
        raise HTTPException(status_code=401, detail="Сначала войдите в аккаунт")

    runtime.busy = True
    runtime.detected_lan_port = None
    runtime.logs.clear()
    runtime.emit("busy", {"busy": True})

    quick_join = body.quick_join_address if body else ""
    try:
        proc, pack = await launch_modpack(
            api=runtime.api(),
            pack_id=pack_id,
            server_url=runtime.cfg.server_url,
            username=user["username"],
            user_uuid=user["uuid"],
            access_token=token,
            ram_mb=runtime.cfg.ram_mb,
            extra_jvm_args=runtime.cfg.jvm_args,
            java_override=runtime.cfg.java_override,
            quick_join_address=quick_join,
            progress_cb=runtime.push_progress,
            log_cb=runtime.push_log,
            lan_port_cb=_on_lan_port_detected,
            on_exit_cb=_on_game_exit,
        )
        runtime.game_proc = proc
        runtime.running_pack = pack
        runtime.emit("game_state", {"running": True, "pack": pack})
        return {"ok": True, "pack": pack}
    except ApiError as exc:
        runtime.push_progress(f"Ошибка: {exc}", 0)
        raise _handle_api_err(exc)
    except Exception as exc:
        runtime.push_progress(f"Ошибка запуска: {exc}", 0)
        raise HTTPException(status_code=500, detail=str(exc))
    finally:
        runtime.busy = False
        runtime.emit("busy", {"busy": False})


def _on_lan_port_detected(port: int) -> None:
    runtime.detected_lan_port = port
    runtime.emit("lan_port_detected", {"port": port})
    if runtime.cfg.auto_lan_share and not runtime.host_tunnel:
        asyncio.create_task(_auto_share_lan(port))


async def _auto_share_lan(port: int) -> None:
    try:
        pack = runtime.running_pack or {}
        user = runtime.cfg.auth.get("user") or {}
        await _start_host_tunnel(
            name=f"Мир {user.get('username', 'Игрок')}",
            port=port,
            modpack_id=pack.get("id", ""),
            modpack_name=pack.get("name", "Сборка"),
            mc_version=pack.get("mc_version", ""),
        )
    except Exception as exc:
        runtime.push_log(f"[Stellaria LAN] Не удалось автоматически открыть комнату: {exc}")


def _on_game_exit(code: int) -> None:
    runtime.game_proc = None
    runtime.running_pack = None
    runtime.detected_lan_port = None
    runtime.emit("game_state", {"running": False, "exit_code": code})


@app.post("/api/modpacks/{pack_id}/sync")
async def sync_only(pack_id: str) -> dict[str, Any]:
    if runtime.busy:
        raise HTTPException(status_code=409, detail="Лаунчер занят")
    runtime.busy = True
    runtime.emit("busy", {"busy": True})
    try:
        info = await sync_modpack(runtime.api(), pack_id, progress_cb=runtime.push_progress)
        return {
            "ok": True,
            "downloaded_count": info["downloaded_count"],
            "total_files": info["total_files"],
        }
    except ApiError as exc:
        raise _handle_api_err(exc)
    finally:
        runtime.busy = False
        runtime.emit("busy", {"busy": False})


@app.post("/api/modpacks/{slug}/open-folder")
async def open_pack_folder(slug: str) -> dict[str, Any]:
    target = (get_instances_dir() / slug).resolve()
    target.mkdir(parents=True, exist_ok=True)
    if os.name == "nt":
        os.startfile(str(target))  # type: ignore[attr-defined]
    return {"ok": True, "path": str(target)}


@app.post("/api/game/stop")
async def stop_game() -> dict[str, Any]:
    if runtime.game_proc and runtime.game_proc.poll() is None:
        runtime.game_proc.terminate()
    return {"ok": True}


# ---------------- LAN Rooms & Tunnels ----------------

@app.get("/api/rooms")
async def list_rooms() -> dict[str, Any]:
    try:
        rooms = await runtime.api().list_rooms()
    except ApiError as exc:
        raise _handle_api_err(exc)
    return {"rooms": rooms}


class HostStartBody(BaseModel):
    name: str = "Мой мир"
    port: int
    modpack_id: str = ""
    modpack_name: str = ""
    mc_version: str = ""


async def _start_host_tunnel(
    *,
    name: str,
    port: int,
    modpack_id: str,
    modpack_name: str,
    mc_version: str,
) -> dict[str, Any]:
    if runtime.host_tunnel:
        await runtime.host_tunnel.stop()
        runtime.host_tunnel = None

    created = await runtime.api().create_room(
        name=name,
        modpack_id=modpack_id,
        modpack_name=modpack_name,
        mc_version=mc_version,
    )
    room = created["room"]
    room_id = created["room_id"]
    host_secret = created["host_secret"]

    def _on_disc(_reason: str) -> None:
        runtime.host_tunnel = None
        runtime.host_room = None
        runtime.emit("lan_state", {"host_room": None})

    tunnel = LanHostTunnel(
        server_url=runtime.cfg.server_url,
        room_id=room_id,
        token=host_secret,
        target_port=port,
        on_disconnect=_on_disc,
    )
    await tunnel.start()
    runtime.host_tunnel = tunnel
    runtime.host_room = {**room, "local_port": port}
    runtime.emit("lan_state", {"host_room": runtime.host_room})
    return runtime.host_room


@app.post("/api/lan/host/start")
async def lan_host_start(body: HostStartBody) -> dict[str, Any]:
    if body.port < 1 or body.port > 65535:
        raise HTTPException(status_code=400, detail="Некорректный порт")
    try:
        room = await _start_host_tunnel(
            name=body.name,
            port=body.port,
            modpack_id=body.modpack_id,
            modpack_name=body.modpack_name,
            mc_version=body.mc_version,
        )
        return {"room": room}
    except ApiError as exc:
        raise _handle_api_err(exc)


@app.post("/api/lan/host/stop")
async def lan_host_stop() -> dict[str, Any]:
    room_id = runtime.host_room.get("room_id") if runtime.host_room else None
    if runtime.host_tunnel:
        await runtime.host_tunnel.stop()
        runtime.host_tunnel = None
    runtime.host_room = None
    if room_id:
        try:
            await runtime.api().close_room(room_id)
        except Exception:
            pass
    runtime.emit("lan_state", {"host_room": None})
    return {"ok": True}


class JoinRoomBody(BaseModel):
    room_id: str
    name: str = "Мир друга"
    host_username: str = ""
    modpack_id: str = ""


@app.post("/api/lan/join")
async def lan_join(body: JoinRoomBody) -> dict[str, Any]:
    token = str(runtime.cfg.auth.get("access_token") or "")
    if not token:
        raise HTTPException(status_code=401, detail="Не авторизован")
    if runtime.guest_tunnel:
        await runtime.guest_tunnel.stop()
        runtime.guest_tunnel = None

    def _on_disc(_reason: str) -> None:
        runtime.guest_tunnel = None
        runtime.guest_room = None
        runtime.emit("lan_state", {"guest_room": None, "guest_local_port": None})

    tunnel = LanGuestTunnel(
        server_url=runtime.cfg.server_url,
        room_id=body.room_id,
        token=token,
        room_name=body.name,
        host_username=body.host_username,
        broadcast=runtime.cfg.lan_broadcast,
        on_disconnect=_on_disc,
    )
    local_port = await tunnel.start()
    runtime.guest_tunnel = tunnel
    runtime.guest_room = {
        "room_id": body.room_id,
        "name": body.name,
        "host_username": body.host_username,
        "modpack_id": body.modpack_id,
        "local_port": local_port,
        "address": f"127.0.0.1:{local_port}",
    }
    runtime.emit("lan_state", {"guest_room": runtime.guest_room, "guest_local_port": local_port})
    return runtime.guest_room


@app.post("/api/lan/leave")
async def lan_leave() -> dict[str, Any]:
    if runtime.guest_tunnel:
        await runtime.guest_tunnel.stop()
        runtime.guest_tunnel = None
    runtime.guest_room = None
    runtime.emit("lan_state", {"guest_room": None, "guest_local_port": None})
    return {"ok": True}


# ---------------- Settings ----------------

class SettingsBody(BaseModel):
    server_url: str | None = None
    ram_mb: int | None = None
    jvm_args: str | None = None
    auto_lan_share: bool | None = None
    lan_broadcast: bool | None = None
    java_override: str | None = None


@app.get("/api/settings")
async def get_settings() -> dict[str, Any]:
    return runtime.state_snapshot()


@app.put("/api/settings")
async def update_settings(body: SettingsBody) -> dict[str, Any]:
    if body.server_url is not None and body.server_url.strip():
        runtime.cfg.server_url = body.server_url.strip().rstrip("/")
    if body.ram_mb is not None:
        runtime.cfg.ram_mb = max(1024, min(32768, body.ram_mb))
    if body.jvm_args is not None:
        runtime.cfg.jvm_args = body.jvm_args.strip()
    if body.auto_lan_share is not None:
        runtime.cfg.auto_lan_share = body.auto_lan_share
    if body.lan_broadcast is not None:
        runtime.cfg.lan_broadcast = body.lan_broadcast
    if body.java_override is not None:
        runtime.cfg.java_override = body.java_override.strip()
    save_config(runtime.cfg)
    return runtime.state_snapshot()


class TestServerBody(BaseModel):
    server_url: str


@app.post("/api/settings/test-server")
async def test_server(body: TestServerBody) -> dict[str, Any]:
    client = StellariaApiClient(body.server_url.strip().rstrip("/"))
    try:
        return await client.health()
    except Exception as exc:
        raise HTTPException(status_code=502, detail=f"Сервер недоступен: {exc}")


@app.post("/api/settings/open-data-dir")
async def open_data_dir() -> dict[str, Any]:
    d = get_data_dir()
    d.mkdir(parents=True, exist_ok=True)
    if os.name == "nt":
        os.startfile(str(d))  # type: ignore[attr-defined]
    return {"ok": True, "path": str(d)}


def _detect_total_ram_mb() -> int:
    if os.name == "nt":
        try:
            class _MemStatus(ctypes.Structure):
                _fields_ = [
                    ("dwLength", ctypes.c_uint32),
                    ("dwMemoryLoad", ctypes.c_uint32),
                    ("ullTotalPhys", ctypes.c_uint64),
                    ("ullAvailPhys", ctypes.c_uint64),
                    ("ullTotalPageFile", ctypes.c_uint64),
                    ("ullAvailPageFile", ctypes.c_uint64),
                    ("ullTotalVirtual", ctypes.c_uint64),
                    ("ullAvailVirtual", ctypes.c_uint64),
                    ("sullAvailExtendedVirtual", ctypes.c_uint64),
                ]

            stat = _MemStatus()
            stat.dwLength = ctypes.sizeof(_MemStatus)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(stat)):  # type: ignore[attr-defined]
                return max(2048, int(stat.ullTotalPhys // (1024 * 1024)))
        except Exception:
            pass
    return 16384


@app.get("/api/system-info")
async def get_system_info() -> dict[str, Any]:
    total_ram_mb = _detect_total_ram_mb()
    t0 = time.perf_counter()
    server_online = False
    ping_ms: int | None = None
    try:
        await runtime.api().health()
        server_online = True
        ping_ms = max(1, int((time.perf_counter() - t0) * 1000))
    except Exception:
        pass
    return {
        "total_ram_mb": total_ram_mb,
        "server_online": server_online,
        "ping_ms": ping_ms,
    }


@app.get("/api/news")
async def get_launcher_news() -> dict[str, Any]:
    try:
        items = await runtime.api().list_news()
        return {"news": items}
    except ApiError as exc:
        if exc.status_code == 404:
            return {
                "news": [
                    {
                        "id": 0,
                        "tag": "ОБНОВЛЕНИЕ",
                        "title": "Stellaria Launcher обновлён",
                        "body": "Добавлены объёмные 3D-слои скинов и лента новостей. Перезапустите start_server.bat, чтобы писать свои новости прямо из веб-админки (/admin).",
                        "pinned": 1,
                        "created_at": "",
                    }
                ]
            }
        return {"news": []}


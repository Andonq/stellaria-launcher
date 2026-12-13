from __future__ import annotations

import secrets
import struct
import uuid
from dataclasses import dataclass, field
from typing import Any

from fastapi import APIRouter, Depends, HTTPException, Query, WebSocket, WebSocketDisconnect
from pydantic import BaseModel

from .auth_api import get_current_user
from .database import get_conn, utc_now_iso

router = APIRouter()

CMD_OPEN = 1
CMD_DATA = 2
CMD_CLOSE = 3
CMD_PING = 4
CMD_PONG = 5
HEADER_STRUCT = struct.Struct("!BI")


def pack_frame(cmd: int, stream_id: int, payload: bytes = b"") -> bytes:
    return HEADER_STRUCT.pack(cmd, stream_id) + payload


def unpack_frame(data: bytes) -> tuple[int, int, bytes]:
    if len(data) < HEADER_STRUCT.size:
        raise ValueError("Frame too short")
    cmd, stream_id = HEADER_STRUCT.unpack_from(data, 0)
    return cmd, stream_id, data[HEADER_STRUCT.size :]


@dataclass
class GuestConnection:
    guest_id: str
    username: str
    ws: WebSocket
    local_to_relay: dict[int, int] = field(default_factory=dict)


@dataclass
class RelayRoom:
    room_id: str
    name: str
    host_user_id: int
    host_username: str
    host_secret: str
    modpack_id: str
    modpack_name: str
    mc_version: str
    max_players: int
    created_at: str
    host_ws: WebSocket | None = None
    guests: dict[str, GuestConnection] = field(default_factory=dict)
    relay_to_guest: dict[int, tuple[str, int]] = field(default_factory=dict)
    next_relay_stream_id: int = 1

    def serialize(self) -> dict[str, Any]:
        return {
            "room_id": self.room_id,
            "name": self.name,
            "host_username": self.host_username,
            "modpack_id": self.modpack_id,
            "modpack_name": self.modpack_name,
            "mc_version": self.mc_version,
            "max_players": self.max_players,
            "players_count": len(self.relay_to_guest),
            "guests_connected": len(self.guests),
            "host_connected": self.host_ws is not None,
            "created_at": self.created_at,
        }


_ROOMS: dict[str, RelayRoom] = {}


def _user_from_token(token: str) -> dict[str, Any] | None:
    if not token:
        return None
    with get_conn() as conn:
        row = conn.execute(
            """
            SELECT u.*
            FROM tokens t
            JOIN users u ON u.id = t.user_id
            WHERE t.access_token = ? AND u.is_banned = 0
            """,
            (token,),
        ).fetchone()
    return dict(row) if row else None


class CreateRoomBody(BaseModel):
    name: str = "Мой мир"
    modpack_id: str = ""
    modpack_name: str = ""
    mc_version: str = ""
    max_players: int = 8


@router.post("/api/rooms")
async def create_room(
    body: CreateRoomBody,
    user: dict[str, Any] = Depends(get_current_user),
) -> dict[str, Any]:
    # Close any previous rooms created by this same user
    stale_ids = [rid for rid, r in _ROOMS.items() if r.host_user_id == user["id"]]
    for rid in stale_ids:
        await _close_room(rid)

    room_id = secrets.token_hex(4).upper()
    host_secret = secrets.token_urlsafe(24)
    room = RelayRoom(
        room_id=room_id,
        name=(body.name.strip() or f"Мир {user['username']}")[:64],
        host_user_id=user["id"],
        host_username=user["username"],
        host_secret=host_secret,
        modpack_id=body.modpack_id.strip(),
        modpack_name=body.modpack_name.strip() or "Сборка",
        mc_version=body.mc_version.strip(),
        max_players=max(2, min(50, body.max_players)),
        created_at=utc_now_iso(),
    )
    _ROOMS[room_id] = room
    return {"room": room.serialize(), "room_id": room_id, "host_secret": host_secret}


@router.get("/api/rooms")
async def list_rooms(
    include_pending: bool = Query(default=False),
    user: dict[str, Any] = Depends(get_current_user),
) -> dict[str, Any]:
    if include_pending and user.get("is_admin"):
        rooms = [r.serialize() for r in _ROOMS.values()]
    else:
        rooms = [r.serialize() for r in _ROOMS.values() if r.host_ws is not None]
    return {"rooms": rooms}


async def _close_room(room_id: str) -> None:
    room = _ROOMS.pop(room_id, None)
    if not room:
        return
    for guest in list(room.guests.values()):
        try:
            await guest.ws.close(code=1000, reason="Room closed")
        except Exception:
            pass
    if room.host_ws is not None:
        try:
            await room.host_ws.close(code=1000, reason="Room closed")
        except Exception:
            pass


@router.delete("/api/rooms/{room_id}")
async def delete_room(
    room_id: str,
    user: dict[str, Any] = Depends(get_current_user),
) -> dict[str, Any]:
    room = _ROOMS.get(room_id)
    if not room:
        raise HTTPException(status_code=404, detail="Комната не найдена")
    if room.host_user_id != user["id"] and not user.get("is_admin"):
        raise HTTPException(status_code=403, detail="Нет прав на закрытие этой комнаты")
    await _close_room(room_id)
    return {"ok": True}


@router.websocket("/ws/relay/host/{room_id}")
async def ws_relay_host(
    websocket: WebSocket,
    room_id: str,
    token: str = Query(default=""),
) -> None:
    room = _ROOMS.get(room_id)
    if not room:
        await websocket.close(code=4404, reason="Room not found")
        return

    authorized = False
    if token and secrets.compare_digest(token, room.host_secret):
        authorized = True
    else:
        user = _user_from_token(token)
        if user and user["id"] == room.host_user_id:
            authorized = True

    if not authorized:
        await websocket.close(code=4403, reason="Forbidden")
        return

    await websocket.accept()
    room.host_ws = websocket

    try:
        while True:
            raw = await websocket.receive_bytes()
            cmd, relay_stream_id, payload = unpack_frame(raw)

            if cmd == CMD_PING:
                await websocket.send_bytes(pack_frame(CMD_PONG, 0))
                continue

            mapping = room.relay_to_guest.get(relay_stream_id)
            if not mapping:
                continue
            guest_id, local_stream_id = mapping
            guest = room.guests.get(guest_id)
            if not guest:
                room.relay_to_guest.pop(relay_stream_id, None)
                continue

            if cmd in (CMD_DATA, CMD_CLOSE):
                try:
                    await guest.ws.send_bytes(pack_frame(cmd, local_stream_id, payload))
                except Exception:
                    pass
                if cmd == CMD_CLOSE:
                    room.relay_to_guest.pop(relay_stream_id, None)
                    guest.local_to_relay.pop(local_stream_id, None)
    except WebSocketDisconnect:
        pass
    except Exception:
        pass
    finally:
        if room.host_ws is websocket:
            room.host_ws = None
        await _close_room(room_id)


@router.websocket("/ws/relay/join/{room_id}")
async def ws_relay_join(
    websocket: WebSocket,
    room_id: str,
    token: str = Query(default=""),
) -> None:
    room = _ROOMS.get(room_id)
    if not room or room.host_ws is None:
        await websocket.close(code=4404, reason="Room unavailable")
        return

    user = _user_from_token(token)
    if not user:
        await websocket.close(code=4401, reason="Unauthorized")
        return

    await websocket.accept()
    guest_id = uuid.uuid4().hex
    guest = GuestConnection(guest_id=guest_id, username=user["username"], ws=websocket)
    room.guests[guest_id] = guest

    try:
        while True:
            raw = await websocket.receive_bytes()
            cmd, local_stream_id, payload = unpack_frame(raw)

            if cmd == CMD_PING:
                await websocket.send_bytes(pack_frame(CMD_PONG, 0))
                continue

            host_ws = room.host_ws
            if host_ws is None:
                break

            if cmd == CMD_OPEN:
                relay_stream_id = room.next_relay_stream_id
                room.next_relay_stream_id = (room.next_relay_stream_id + 1) & 0xFFFFFFFF
                if room.next_relay_stream_id == 0:
                    room.next_relay_stream_id = 1
                guest.local_to_relay[local_stream_id] = relay_stream_id
                room.relay_to_guest[relay_stream_id] = (guest_id, local_stream_id)
                await host_ws.send_bytes(pack_frame(CMD_OPEN, relay_stream_id, payload))
            elif cmd == CMD_DATA:
                relay_stream_id = guest.local_to_relay.get(local_stream_id)
                if relay_stream_id is not None:
                    await host_ws.send_bytes(pack_frame(CMD_DATA, relay_stream_id, payload))
            elif cmd == CMD_CLOSE:
                relay_stream_id = guest.local_to_relay.pop(local_stream_id, None)
                if relay_stream_id is not None:
                    room.relay_to_guest.pop(relay_stream_id, None)
                    await host_ws.send_bytes(pack_frame(CMD_CLOSE, relay_stream_id))
    except WebSocketDisconnect:
        pass
    except Exception:
        pass
    finally:
        room.guests.pop(guest_id, None)
        host_ws = room.host_ws
        for local_id, relay_id in list(guest.local_to_relay.items()):
            room.relay_to_guest.pop(relay_id, None)
            if host_ws is not None:
                try:
                    await host_ws.send_bytes(pack_frame(CMD_CLOSE, relay_id))
                except Exception:
                    pass

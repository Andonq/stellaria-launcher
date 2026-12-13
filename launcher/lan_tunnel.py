from __future__ import annotations

import asyncio
import contextlib
import socket
import struct
from typing import Callable

import websockets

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


def http_to_ws_url(http_url: str) -> str:
    url = http_url.strip().rstrip("/")
    if url.startswith("https://"):
        return "wss://" + url[len("https://") :]
    if url.startswith("http://"):
        return "ws://" + url[len("http://") :]
    return url


class LanHostTunnel:
    """Forwards incoming relay streams from friends to local Minecraft LAN port."""

    def __init__(
        self,
        server_url: str,
        room_id: str,
        token: str,
        target_port: int,
        target_host: str = "127.0.0.1",
        on_disconnect: Callable[[str], None] | None = None,
    ):
        self.ws_url = f"{http_to_ws_url(server_url)}/ws/relay/host/{room_id}?token={token}"
        self.room_id = room_id
        self.target_host = target_host
        self.target_port = target_port
        self.on_disconnect = on_disconnect
        self._ws = None
        self._stop = asyncio.Event()
        self._streams: dict[int, asyncio.StreamWriter] = {}
        self._pending_buffers: dict[int, list[bytes]] = {}
        self._pending_closed: set[int] = set()
        self._tasks: set[asyncio.Task] = set()
        self._main_task: asyncio.Task | None = None

    async def start(self) -> None:
        self._ws = await websockets.connect(self.ws_url, max_size=None, ping_interval=None)
        self._main_task = asyncio.create_task(self._run())

    async def _run(self) -> None:
        ping_task = asyncio.create_task(self._ping_loop())
        reason = "stopped"
        try:
            assert self._ws is not None
            async for raw in self._ws:
                if not isinstance(raw, (bytes, bytearray)):
                    continue
                cmd, stream_id, payload = unpack_frame(bytes(raw))
                if cmd == CMD_OPEN:
                    self._pending_buffers[stream_id] = []
                    self._pending_closed.discard(stream_id)
                    t = asyncio.create_task(self._open_local_stream(stream_id))
                    self._tasks.add(t)
                    t.add_done_callback(self._tasks.discard)
                elif cmd == CMD_DATA:
                    writer = self._streams.get(stream_id)
                    if writer and not writer.is_closing():
                        writer.write(payload)
                        await writer.drain()
                    elif stream_id in self._pending_buffers:
                        self._pending_buffers[stream_id].append(payload)
                elif cmd == CMD_CLOSE:
                    writer = self._streams.pop(stream_id, None)
                    if writer and not writer.is_closing():
                        writer.close()
                    elif stream_id in self._pending_buffers:
                        self._pending_closed.add(stream_id)
        except Exception as exc:
            reason = str(exc)
        finally:
            ping_task.cancel()
            with contextlib.suppress(asyncio.CancelledError, Exception):
                await ping_task
            await self._cleanup_streams()
            if self.on_disconnect and not self._stop.is_set():
                self.on_disconnect(reason)

    async def _open_local_stream(self, stream_id: int) -> None:
        writer: asyncio.StreamWriter | None = None
        try:
            reader, writer = await asyncio.open_connection(self.target_host, self.target_port)
            buffered = self._pending_buffers.pop(stream_id, [])
            for chunk in buffered:
                writer.write(chunk)
            if buffered:
                await writer.drain()
            if stream_id in self._pending_closed:
                self._pending_closed.discard(stream_id)
                writer.close()
                return
            self._streams[stream_id] = writer
            while not self._stop.is_set():
                chunk = await reader.read(32768)
                if not chunk:
                    break
                if self._ws is not None:
                    await self._ws.send(pack_frame(CMD_DATA, stream_id, chunk))
        except Exception:
            pass
        finally:
            self._pending_buffers.pop(stream_id, None)
            self._pending_closed.discard(stream_id)
            self._streams.pop(stream_id, None)
            if writer and not writer.is_closing():
                writer.close()
            if self._ws is not None:
                with contextlib.suppress(Exception):
                    await self._ws.send(pack_frame(CMD_CLOSE, stream_id))

    async def _ping_loop(self) -> None:
        while not self._stop.is_set():
            await asyncio.sleep(15)
            if self._ws is not None:
                with contextlib.suppress(Exception):
                    await self._ws.send(pack_frame(CMD_PING, 0))

    async def _cleanup_streams(self) -> None:
        for w in list(self._streams.values()):
            if not w.is_closing():
                w.close()
        self._streams.clear()
        for t in list(self._tasks):
            t.cancel()

    async def stop(self) -> None:
        self._stop.set()
        if self._ws is not None:
            with contextlib.suppress(Exception):
                await self._ws.close()
        await self._cleanup_streams()
        if self._main_task:
            self._main_task.cancel()
            with contextlib.suppress(asyncio.CancelledError, Exception):
                await self._main_task


class LanBroadcaster:
    """Broadcasts a Minecraft LAN discovery datagram on 224.0.2.60:4445."""

    def __init__(self, motd: str, port: int):
        self.motd = motd
        self.port = port
        self._stop = asyncio.Event()
        self._task: asyncio.Task | None = None

    def start(self) -> None:
        self._task = asyncio.create_task(self._loop())

    async def _loop(self) -> None:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM, socket.IPPROTO_UDP)
        sock.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 2)
        payload = f"[MOTD]{self.motd}[/MOTD][AD]{self.port}[/AD]".encode("utf-8")
        try:
            while not self._stop.is_set():
                with contextlib.suppress(Exception):
                    sock.sendto(payload, ("224.0.2.60", 4445))
                with contextlib.suppress(asyncio.TimeoutError):
                    await asyncio.wait_for(self._stop.wait(), timeout=1.5)
        finally:
            sock.close()

    async def stop(self) -> None:
        self._stop.set()
        if self._task:
            with contextlib.suppress(asyncio.CancelledError, Exception):
                await self._task


class LanGuestTunnel:
    """Exposes a friend's remote LAN room as 127.0.0.1:<local_port>."""

    def __init__(
        self,
        server_url: str,
        room_id: str,
        token: str,
        room_name: str = "Мир друга",
        host_username: str = "",
        broadcast: bool = True,
        on_disconnect: Callable[[str], None] | None = None,
    ):
        self.ws_url = f"{http_to_ws_url(server_url)}/ws/relay/join/{room_id}?token={token}"
        self.room_id = room_id
        self.room_name = room_name
        self.host_username = host_username
        self.broadcast = broadcast
        self.on_disconnect = on_disconnect

        self._ws = None
        self._server: asyncio.AbstractServer | None = None
        self.local_port: int = 0
        self._next_stream_id = 1
        self._streams: dict[int, asyncio.StreamWriter] = {}
        self._stop = asyncio.Event()
        self._ws_task: asyncio.Task | None = None
        self._broadcaster: LanBroadcaster | None = None

    async def start(self) -> int:
        self._ws = await websockets.connect(self.ws_url, max_size=None, ping_interval=None)
        self._server = await asyncio.start_server(self._handle_client, "127.0.0.1", 0)
        sock = self._server.sockets[0]
        self.local_port = int(sock.getsockname()[1])
        self._ws_task = asyncio.create_task(self._ws_loop())

        if self.broadcast:
            motd = f"✦ Stellaria: {self.room_name}" + (f" ({self.host_username})" if self.host_username else "")
            self._broadcaster = LanBroadcaster(motd=motd, port=self.local_port)
            self._broadcaster.start()
        return self.local_port

    async def _handle_client(self, reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
        stream_id = self._next_stream_id
        self._next_stream_id = (self._next_stream_id + 1) & 0xFFFFFFFF
        if self._next_stream_id == 0:
            self._next_stream_id = 1
        self._streams[stream_id] = writer

        try:
            if self._ws is not None:
                await self._ws.send(pack_frame(CMD_OPEN, stream_id))
            while not self._stop.is_set():
                chunk = await reader.read(32768)
                if not chunk:
                    break
                if self._ws is not None:
                    await self._ws.send(pack_frame(CMD_DATA, stream_id, chunk))
        except Exception:
            pass
        finally:
            self._streams.pop(stream_id, None)
            if not writer.is_closing():
                writer.close()
            if self._ws is not None:
                with contextlib.suppress(Exception):
                    await self._ws.send(pack_frame(CMD_CLOSE, stream_id))

    async def _ws_loop(self) -> None:
        ping_task = asyncio.create_task(self._ping_loop())
        reason = "stopped"
        try:
            assert self._ws is not None
            async for raw in self._ws:
                if not isinstance(raw, (bytes, bytearray)):
                    continue
                cmd, stream_id, payload = unpack_frame(bytes(raw))
                if cmd == CMD_DATA:
                    writer = self._streams.get(stream_id)
                    if writer and not writer.is_closing():
                        writer.write(payload)
                        await writer.drain()
                elif cmd == CMD_CLOSE:
                    writer = self._streams.pop(stream_id, None)
                    if writer and not writer.is_closing():
                        writer.close()
        except Exception as exc:
            reason = str(exc)
        finally:
            ping_task.cancel()
            with contextlib.suppress(asyncio.CancelledError, Exception):
                await ping_task
            for w in list(self._streams.values()):
                if not w.is_closing():
                    w.close()
            self._streams.clear()
            if self.on_disconnect and not self._stop.is_set():
                self.on_disconnect(reason)

    async def _ping_loop(self) -> None:
        while not self._stop.is_set():
            await asyncio.sleep(15)
            if self._ws is not None:
                with contextlib.suppress(Exception):
                    await self._ws.send(pack_frame(CMD_PING, 0))

    async def stop(self) -> None:
        self._stop.set()
        if self._broadcaster:
            await self._broadcaster.stop()
        if self._server:
            self._server.close()
            with contextlib.suppress(Exception):
                await self._server.wait_closed()
        if self._ws is not None:
            with contextlib.suppress(Exception):
                await self._ws.close()
        for w in list(self._streams.values()):
            if not w.is_closing():
                w.close()
        self._streams.clear()
        if self._ws_task:
            self._ws_task.cancel()
            with contextlib.suppress(asyncio.CancelledError, Exception):
                await self._ws_task

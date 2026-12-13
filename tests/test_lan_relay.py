from __future__ import annotations

import asyncio

import httpx
import pytest

from launcher.lan_tunnel import LanGuestTunnel, LanHostTunnel


async def _echo_handler(reader: asyncio.StreamReader, writer: asyncio.StreamWriter) -> None:
    try:
        while True:
            data = await reader.read(65536)
            if not data:
                break
            writer.write(b"ECHO:" + data)
            await writer.drain()
    finally:
        writer.close()


@pytest.mark.asyncio
async def test_lan_relay_host_and_two_concurrent_guests(running_server: str) -> None:
    # Start mock local Minecraft LAN TCP server
    mock_mc = await asyncio.start_server(_echo_handler, "127.0.0.1", 0)
    mc_port = int(mock_mc.sockets[0].getsockname()[1])

    try:
        async with httpx.AsyncClient(base_url=running_server) as client:
            r_host = await client.post(
                "/api/auth/register",
                json={"username": "HostUser", "password": "pw1234", "invite_code": "STELLARIA-START"},
            )
            assert r_host.status_code == 200
            host_token = r_host.json()["access_token"]

            r_g1 = await client.post(
                "/api/auth/register",
                json={"username": "GuestOne", "password": "pw1234", "invite_code": "STELLARIA-START"},
            )
            assert r_g1.status_code == 200
            g1_token = r_g1.json()["access_token"]

            r_g2 = await client.post(
                "/api/auth/register",
                json={"username": "GuestTwo", "password": "pw1234", "invite_code": "STELLARIA-START"},
            )
            assert r_g2.status_code == 200
            g2_token = r_g2.json()["access_token"]

            r_room = await client.post(
                "/api/rooms",
                headers={"Authorization": f"Bearer {host_token}"},
                json={"name": "Космос", "modpack_name": "Stellar", "mc_version": "1.20.1"},
            )
            assert r_room.status_code == 200
            room_id = r_room.json()["room_id"]
            host_secret = r_room.json()["host_secret"]

            host_tunnel = LanHostTunnel(
                server_url=running_server,
                room_id=room_id,
                token=host_secret,
                target_port=mc_port,
            )
            await host_tunnel.start()

            guest1 = LanGuestTunnel(
                server_url=running_server,
                room_id=room_id,
                token=g1_token,
                room_name="Космос",
                host_username="HostUser",
                broadcast=False,
            )
            guest2 = LanGuestTunnel(
                server_url=running_server,
                room_id=room_id,
                token=g2_token,
                room_name="Космос",
                host_username="HostUser",
                broadcast=False,
            )
            port1 = await guest1.start()
            port2 = await guest2.start()

            # Verify room is listed publicly now that host is connected
            r_list = await client.get(
                "/api/rooms",
                headers={"Authorization": f"Bearer {g1_token}"},
            )
            assert r_list.status_code == 200
            assert any(r["room_id"] == room_id for r in r_list.json()["rooms"])

            async def _roundtrip(port: int, payload: bytes) -> bytes:
                reader, writer = await asyncio.open_connection("127.0.0.1", port)
                writer.write(payload)
                await writer.drain()
                expected_len = len(b"ECHO:" + payload)
                received = await reader.readexactly(expected_len)
                writer.close()
                await writer.wait_closed()
                return received

            res1, res2 = await asyncio.wait_for(
                asyncio.gather(
                    _roundtrip(port1, b"hello-from-friend-1-" + b"X" * 4096),
                    _roundtrip(port2, b"hello-from-friend-2-" + b"Y" * 4096),
                ),
                timeout=10.0,
            )
            assert res1 == b"ECHO:hello-from-friend-1-" + b"X" * 4096
            assert res2 == b"ECHO:hello-from-friend-2-" + b"Y" * 4096

            await guest1.stop()
            await guest2.stop()
            await host_tunnel.stop()
    finally:
        mock_mc.close()
        await mock_mc.wait_closed()
